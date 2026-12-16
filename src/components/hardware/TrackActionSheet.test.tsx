import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DownloadEntry, Track } from "../../types";

const mockDownloadTracks = vi.fn<(tracks: Track[]) => Promise<void>>().mockResolvedValue(undefined);
const mockDeleteDownload = vi.fn<(key: string) => Promise<void>>().mockResolvedValue(undefined);
const mockListDownloads = vi.fn<() => Promise<DownloadEntry[]>>().mockResolvedValue([]);
const mockListSyncedCollections = vi.fn<() => Promise<string[]>>().mockResolvedValue([]);

vi.mock("../../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      downloadTracks: (tracks: Track[]) => mockDownloadTracks(tracks),
      deleteDownload: (key: string) => mockDeleteDownload(key),
      listDownloads: () => mockListDownloads(),
      listSyncedCollections: () => mockListSyncedCollections(),
    },
  };
});

import { TrackActionSheet } from "./TrackActionSheet";
import { useSpotMelStore } from "../../store/useSpotMelStore";

const remoteTrack: Track = {
  id: "vid123",
  provider: "ytmusic",
  title: "Mujer Amante",
  artists: [{ id: "uc1", name: "Rata Blanca" }],
  album: { id: "al1", name: "Magos, Espadas y Rosas", coverUrl: null },
  durationMs: 360000,
  coverUrl: null,
  isrc: null,
  explicit: false,
  externalUri: "https://music.youtube.com/watch?v=vid123",
  localPath: null,
  ytVideoId: "vid123",
};

const localFlacTrack: Track = {
  id: "/music/01.flac",
  provider: "local",
  title: "La Leyenda del Hada y el Mago",
  artists: [{ id: "", name: "Rata Blanca" }],
  album: { id: "Magos", name: "Magos", coverUrl: null },
  durationMs: 320000,
  coverUrl: null,
  isrc: null,
  explicit: false,
  externalUri: null,
  localPath: "/music/01.flac",
  ytVideoId: null,
};

describe("TrackActionSheet", () => {
  beforeEach(() => {
    mockDownloadTracks.mockClear();
    mockDeleteDownload.mockClear();
    useSpotMelStore.setState({
      language: "es",
      downloads: [],
      addToPlaylistTrack: null,
      shareTrack: null,
      toast: null,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders quick actions including queue, add to playlist, and download offline", () => {
    const onClose = vi.fn();
    const onOpenQueue = vi.fn();
    render(
      <TrackActionSheet
        track={remoteTrack}
        open={true}
        onClose={onClose}
        onOpenQueue={onOpenQueue}
        onSourcePicker={vi.fn()}
      />,
    );

    expect(screen.getByText("Abrir cola de reproducción")).toBeTruthy();
    expect(screen.getByText("Añadir a playlist")).toBeTruthy();
    expect(screen.getByText("Descargar offline")).toBeTruthy();

    fireEvent.click(screen.getByText("Añadir a playlist"));
    expect(useSpotMelStore.getState().addToPlaylistTrack?.id).toBe("vid123");
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByText("Descargar offline"));
    expect(mockDownloadTracks).toHaveBeenCalledWith([remoteTrack]);
  });

  it("shows download progress percentage and remove download states", () => {
    useSpotMelStore.setState({
      downloads: [
        {
          trackKey: "ytmusic:vid123",
          provider: "ytmusic",
          trackId: "vid123",
          title: "Mujer Amante",
          artist: "Rata Blanca",
          album: null,
          coverUrl: null,
          durationMs: 360000,
          filePath: "/tmp/vid123.opus",
          format: "opus",
          fileSize: 1024,
          status: "downloading",
          progress: 0.42,
          createdAt: 1,
        },
      ],
    });

    const { rerender } = render(
      <TrackActionSheet track={remoteTrack} open={true} onClose={vi.fn()} />,
    );
    expect(screen.getByText("Descargando (42%)")).toBeTruthy();

    useSpotMelStore.setState({
      downloads: [
        {
          ...useSpotMelStore.getState().downloads[0],
          status: "completed",
          progress: 1,
        },
      ],
    });
    rerender(<TrackActionSheet track={remoteTrack} open={true} onClose={vi.fn()} />);

    const removeBtn = screen.getByText("Quitar descarga");
    fireEvent.click(removeBtn);
    expect(mockDeleteDownload).toHaveBeenCalledWith("ytmusic:vid123");
  });

  it("hides offline download and remote source actions for local FLAC/MP3 files", () => {
    render(
      <TrackActionSheet
        track={localFlacTrack}
        open={true}
        onClose={vi.fn()}
        onSourcePicker={vi.fn()}
      />,
    );

    expect(screen.getByText("Añadir a playlist")).toBeTruthy();
    expect(screen.queryByText("Descargar offline")).toBeNull();
    expect(screen.queryByText("Cambiar fuente de audio")).toBeNull();
    expect(screen.queryByText("Abrir en Spotify")).toBeNull();
  });
});
