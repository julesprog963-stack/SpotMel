import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { UpdateInfo } from "../types";

const mockOpenReleaseUrl = vi.fn<(url: string) => Promise<void>>().mockResolvedValue(undefined);

vi.mock("../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      openReleaseUrl: (url: string) => mockOpenReleaseUrl(url),
    },
  };
});

import { UpdateModal } from "./UpdateModal";
import { useSpotMelStore } from "../store/useSpotMelStore";

const sampleUpdate: UpdateInfo = {
  currentVersion: "1.0.15",
  latestVersion: "1.0.16",
  hasUpdate: true,
  title: "SpotMel v1.0.16 (Beta funcional)",
  notes: "Fix updater",
  highlights: ["Popup automático de actualización reparado"],
  publishedAt: "2026-12-14T19:04:23Z",
  releaseUrl: "https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.16",
  downloadUrl: "https://github.com/julesprog963-stack/SpotMel/releases/download/v1.0.16/SpotMel-v1.0.16-linux-amd64.deb",
  assetName: "SpotMel-v1.0.16-linux-amd64.deb",
  assetSizeBytes: 11226634,
};

describe("UpdateModal", () => {
  beforeEach(() => {
    localStorage.clear();
    mockOpenReleaseUrl.mockReset();
    mockOpenReleaseUrl.mockResolvedValue(undefined);
    useSpotMelStore.setState({
      language: "es",
      welcomeDone: true,
      updateInfo: sampleUpdate,
      updateModalOpen: true,
      toast: null,
    });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("stays unmounted while suspended or before welcome is completed", () => {
    const { rerender } = render(<UpdateModal suspended={true} />);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();

    useSpotMelStore.setState({ welcomeDone: false });
    rerender(<UpdateModal suspended={false} />);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });

  it("renders into document.body via portal when active and triggers download/dismiss", () => {
    render(<UpdateModal suspended={false} />);

    const dialog = document.body.querySelector("[role='dialog']");
    expect(dialog).not.toBeNull();
    expect(screen.getByText("v1.0.15 → v1.0.16")).toBeTruthy();
    expect(screen.getByText("Popup automático de actualización reparado")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Descargar actualización/i }));
    expect(mockOpenReleaseUrl).toHaveBeenCalledWith(sampleUpdate.downloadUrl);

    fireEvent.click(screen.getByRole("button", { name: /Omitir esta versión/i }));
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);
    expect(localStorage.getItem("spotmel-dismissed-update")).toBe("1.0.16");
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });

  it("ignores Escape within 450ms of opening and closes once 450ms has elapsed", () => {
    vi.useFakeTimers();
    render(<UpdateModal suspended={false} />);

    act(() => {
      vi.advanceTimersByTime(449);
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(useSpotMelStore.getState().updateModalOpen).toBe(true);
    expect(document.body.querySelector("[role='dialog']")).not.toBeNull();

    act(() => {
      vi.advanceTimersByTime(1);
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(useSpotMelStore.getState().updateModalOpen).toBe(false);
    expect(localStorage.getItem("spotmel-dismissed-update")).toBeNull();
  });

  it("renders notes fallback when highlights is empty and shows toast on openReleaseUrl failure", async () => {
    useSpotMelStore.setState({
      updateInfo: {
        ...sampleUpdate,
        highlights: [],
        notes: "Notas directas de la release",
      },
    });
    mockOpenReleaseUrl.mockRejectedValueOnce("No se pudo abrir navegador");

    const { rerender } = render(<UpdateModal suspended={false} />);
    expect(screen.getByText("Notas directas de la release")).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Descargar actualización/i }));
    });
    expect(useSpotMelStore.getState().toast).toBe("No se pudo abrir navegador");

    useSpotMelStore.setState({
      updateInfo: {
        ...sampleUpdate,
        highlights: [],
        notes: "",
      },
    });
    rerender(<UpdateModal suspended={false} />);
    expect(screen.getByText("Incluye mejoras de rendimiento y estabilidad.")).toBeTruthy();
  });
});
