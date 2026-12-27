import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { UpdateInfo } from "../types";

const mockCheckAppUpdate = vi.fn<() => Promise<UpdateInfo>>();

vi.mock("../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      checkAppUpdate: () => mockCheckAppUpdate(),
    },
  };
});

import { isTrackLiked, trackKey, trackSignature } from "../api";
import { useSpotMelStore } from "./useSpotMelStore";

const availableUpdate: UpdateInfo = {
  currentVersion: "1.0.16",
  latestVersion: "1.0.17",
  hasUpdate: true,
  title: "SpotMel v1.0.17",
  notes: "Notes",
  highlights: ["YouTube Music + Local Library + Quick Actions"],
  publishedAt: "2026-12-15T19:04:23Z",
  releaseUrl: "https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.17",
  downloadUrl: "https://github.com/julesprog963-stack/SpotMel/releases/download/v1.0.17/SpotMel-v1.0.17-linux-amd64.deb",
  assetName: "SpotMel-v1.0.17-linux-amd64.deb",
  assetSizeBytes: 11226634,
};

const upToDateInfo: UpdateInfo = {
  ...availableUpdate,
  currentVersion: "1.0.17",
  hasUpdate: false,
};

describe("useSpotMelStore update and welcome state", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    localStorage.clear();
    mockCheckAppUpdate.mockReset();
    useSpotMelStore.setState({
      initialized: true,
      networkOffline: false,
      settings: null,
      language: "es",
      updateInfo: null,
      updateModalOpen: false,
      checkingUpdate: false,
      lastUpdateCheckAt: 0,
      lastUpdateCheckOk: false,
      welcomeDone: false,
      toast: null,
    });
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("opens update modal only when an update is available", () => {
    useSpotMelStore.getState().openUpdateModal();
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);

    useSpotMelStore.setState({ updateInfo: availableUpdate });
    useSpotMelStore.getState().openUpdateModal();
    expect(useSpotMelStore.getState().updateModalOpen).toBe(true);
  });

  it("persists dismissed version only when skipThisVersion is true and persists welcomeDone", () => {
    useSpotMelStore.setState({ updateInfo: availableUpdate, updateModalOpen: true });
    useSpotMelStore.getState().closeUpdateModal(false);
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);
    expect(localStorage.getItem("spotmel-dismissed-update")).toBeNull();

    useSpotMelStore.setState({ updateModalOpen: true });
    useSpotMelStore.getState().closeUpdateModal(true);
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);
    expect(localStorage.getItem("spotmel-dismissed-update")).toBe("1.0.17");

    useSpotMelStore.getState().completeWelcome();
    expect(useSpotMelStore.getState().welcomeDone).toBe(true);
    expect(localStorage.getItem("spotmel-welcome-done-v1")).toBe("1");
  });

  it("respects dismissed versions on automatic checks but opens on manual check", async () => {
    localStorage.setItem("spotmel-dismissed-update", "1.0.17");
    mockCheckAppUpdate.mockResolvedValue(availableUpdate);

    await useSpotMelStore.getState().checkForUpdates(false);
    expect(mockCheckAppUpdate).toHaveBeenCalledTimes(1);
    expect(mockCheckAppUpdate).toHaveBeenCalledWith();
    expect(useSpotMelStore.getState().updateInfo?.latestVersion).toBe("1.0.17");
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);

    await useSpotMelStore.getState().checkForUpdates(true);
    expect(mockCheckAppUpdate).toHaveBeenCalledTimes(2);
    expect(mockCheckAppUpdate).toHaveBeenCalledWith();
    expect(useSpotMelStore.getState().updateModalOpen).toBe(true);
  });

  it("clears cached update when hasUpdate is false and only toasts on manual checks", async () => {
    localStorage.setItem("spotmel-cached-update", JSON.stringify(availableUpdate));
    mockCheckAppUpdate.mockResolvedValue(upToDateInfo);

    await useSpotMelStore.getState().checkForUpdates(false);
    expect(mockCheckAppUpdate).toHaveBeenCalledWith();
    expect(localStorage.getItem("spotmel-cached-update")).toBeNull();
    expect(useSpotMelStore.getState().lastUpdateCheckOk).toBe(true);
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);
    expect(useSpotMelStore.getState().toast).toBeNull();

    await useSpotMelStore.getState().checkForUpdates(true);
    expect(useSpotMelStore.getState().toast).toBe("Ya tienes la última versión (v1.0.17)");
  });

  it("handles update check failures and prevents re-entrant checks while checkingUpdate is true", async () => {
    useSpotMelStore.setState({ checkingUpdate: true });
    await useSpotMelStore.getState().checkForUpdates(true);
    expect(mockCheckAppUpdate).not.toHaveBeenCalled();

    useSpotMelStore.setState({ checkingUpdate: false });
    mockCheckAppUpdate.mockRejectedValueOnce("timeout en api");
    await useSpotMelStore.getState().checkForUpdates(false);
    expect(useSpotMelStore.getState().checkingUpdate).toBe(false);
    expect(useSpotMelStore.getState().lastUpdateCheckOk).toBe(false);
    expect(useSpotMelStore.getState().toast).toBeNull();

    mockCheckAppUpdate.mockRejectedValueOnce("fallo remoto");
    await useSpotMelStore.getState().checkForUpdates(true);
    expect(useSpotMelStore.getState().checkingUpdate).toBe(false);
    expect(useSpotMelStore.getState().lastUpdateCheckOk).toBe(false);
    expect(useSpotMelStore.getState().toast).toBe("No se pudo comprobar actualizaciones: fallo remoto");
  });

  it("gates maybeAutoCheckUpdates by initialization, offline state, and 10-minute cooldown", async () => {
    mockCheckAppUpdate.mockResolvedValue(upToDateInfo);

    useSpotMelStore.setState({ initialized: false });
    useSpotMelStore.getState().maybeAutoCheckUpdates();
    expect(mockCheckAppUpdate).not.toHaveBeenCalled();

    useSpotMelStore.setState({ initialized: true, networkOffline: true });
    useSpotMelStore.getState().maybeAutoCheckUpdates();
    expect(mockCheckAppUpdate).not.toHaveBeenCalled();

    useSpotMelStore.setState({
      networkOffline: false,
      settings: { offlineMode: true } as never,
    });
    useSpotMelStore.getState().maybeAutoCheckUpdates();
    expect(mockCheckAppUpdate).not.toHaveBeenCalled();

    const now = Date.now();
    useSpotMelStore.setState({
      settings: null,
      lastUpdateCheckAt: now - 5 * 60_000,
      lastUpdateCheckOk: true,
    });
    useSpotMelStore.getState().maybeAutoCheckUpdates();
    expect(mockCheckAppUpdate).not.toHaveBeenCalled();

    useSpotMelStore.setState({
      lastUpdateCheckAt: now - 10 * 60_000,
      lastUpdateCheckOk: true,
    });
    useSpotMelStore.getState().maybeAutoCheckUpdates();
    await vi.runAllTimersAsync();
    expect(mockCheckAppUpdate).toHaveBeenCalledTimes(1);
    expect(mockCheckAppUpdate).toHaveBeenCalledWith();
  });

  it("matches liked songs across Spotify and YouTube Music ignoring diacritics", () => {
    const spTrack = {
      id: "sp_aire",
      provider: "spotify" as const,
      title: "Aire soy",
      artists: [{ id: "a1", name: "Miguel Bosé" }],
      album: null,
      durationMs: 210_000,
      coverUrl: null,
      isrc: null,
      explicit: false,
      externalUri: null,
      localPath: null,
      ytVideoId: null,
    };
    const ytTrack = {
      ...spTrack,
      id: "yt_aire",
      provider: "ytmusic" as const,
      title: "Aire soy (Official Audio)",
      artists: [{ id: "", name: "Miguel Bose" }],
      ytVideoId: "yt_aire",
    };

    const likedKeys = new Set([trackKey(spTrack)]);
    const likedSigs = new Set([trackSignature(spTrack)]);
    expect(isTrackLiked(ytTrack, likedKeys, likedSigs)).toBe(true);
  });

  it("does not falsely mark live or unplugged versions as liked when only studio track is liked", async () => {
    const { isTrackLiked, trackKey, trackSignature, stripAccentsLower } = await import("../api");
    const studioTrack = {
      id: "sp_via",
      provider: "spotify" as const,
      title: "Vía Láctea",
      artists: [{ id: "", name: "Zoé" }],
      album: null,
      durationMs: 245000,
      coverUrl: null,
      isrc: null,
      explicit: false,
      externalUri: null,
      localPath: null,
      ytVideoId: null,
    };
    const unplugged = { ...studioTrack, id: "sp_unp", title: "Vía Láctea (MTV Unplugged)" };
    const live = { ...studioTrack, id: "sp_live", title: "Vía Láctea (Live 281111)" };
    const officialAudio = {
      ...studioTrack,
      id: "yt_via",
      provider: "ytmusic" as const,
      title: "Vía Láctea (Official Audio)",
      artists: [{ id: "", name: "Zoe" }],
    };

    const likedKeys = new Set([trackKey(studioTrack)]);
    const likedSigs = new Set([trackSignature(studioTrack)]);
    expect(isTrackLiked(officialAudio, likedKeys, likedSigs)).toBe(true);
    expect(isTrackLiked(unplugged, likedKeys, likedSigs)).toBe(false);
    expect(isTrackLiked(live, likedKeys, likedSigs)).toBe(false);
    expect(stripAccentsLower("Vía Láctea")).toContain("via");
    expect(stripAccentsLower("Rincón Yucateco")).toContain("rincon");
  });
});
