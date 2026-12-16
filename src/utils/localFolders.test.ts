import { describe, expect, it } from "vitest";
import type { Track } from "../types";
import {
  formatLocalDirLabel,
  getLocalDirLeafName,
  getTrackFolderName,
  groupLocalTracksByFolder,
} from "./localFolders";

function makeTrack(overrides: Partial<Track>): Track {
  return {
    id: overrides.id ?? "t1",
    provider: "local",
    title: overrides.title ?? "Song",
    artists: overrides.artists ?? [{ id: "", name: "Artist" }],
    album: overrides.album ?? null,
    durationMs: overrides.durationMs ?? 120_000,
    coverUrl: overrides.coverUrl ?? null,
    isrc: null,
    explicit: false,
    externalUri: null,
    localPath: overrides.localPath ?? null,
    localFolder: overrides.localFolder ?? null,
    ytVideoId: null,
  };
}

describe("localFolders", () => {
  it("formats POSIX and Android SAF tree labels cleanly", () => {
    expect(formatLocalDirLabel("/home/jules/Music/Flac Albums/")).toBe("…/Music/Flac Albums");
    expect(
      formatLocalDirLabel(
        "content://com.android.externalstorage.documents/tree/primary%3ADownload%2FMusica%20Offline",
      ),
    ).toBe("Interno/Download/Musica Offline");
  });

  it("extracts leaf directory names from SAF and POSIX paths", () => {
    expect(
      getLocalDirLeafName(
        "content://com.android.externalstorage.documents/tree/primary%3ADownload%2FMusica%20Offline",
      ),
    ).toBe("Musica Offline");
    expect(getLocalDirLeafName("/home/user/Music/Rock/")).toBe("Rock");
  });

  it("resolves track folder name from localFolder, SAF URI, POSIX path, or album fallback", () => {
    expect(
      getTrackFolderName(
        makeTrack({
          localFolder: "Musica Offline",
          localPath: "content://media/external/audio/media/42",
          album: { id: "a", name: "Album Real", coverUrl: null },
        }),
      ),
    ).toBe("Musica Offline");

    expect(
      getTrackFolderName(
        makeTrack({
          localPath:
            "content://com.android.externalstorage.documents/tree/primary%3ADownload%2FMusica%20Offline/document/primary%3ADownload%2FMusica%20Offline%2FXoloitzcuintle%20Chicloso.mp4",
        }),
      ),
    ).toBe("Musica Offline");

    expect(
      getTrackFolderName(
        makeTrack({
          localPath: "/home/user/Music/Soda Stereo/Persiana.flac",
        }),
      ),
    ).toBe("Soda Stereo");

    expect(
      getTrackFolderName(
        makeTrack({
          localPath: "content://media/external/audio/media/17",
          album: { id: "al", name: "Brand Music 2022", coverUrl: null },
        }),
      ),
    ).toBe("Brand Music 2022");

    expect(
      getTrackFolderName(
        makeTrack({
          localPath: "content://media/external/audio/media/99",
        }),
        "Otros",
      ),
    ).toBe("Otros");
  });

  it("groups tracks case-insensitively by folder, picks first cover, and sorts alphabetically", () => {
    const groups = groupLocalTracksByFolder([
      makeTrack({ id: "1", title: "Track B", localFolder: "Rock", coverUrl: null }),
      makeTrack({ id: "2", title: "Track C", localFolder: "rock", coverUrl: "data:image/jpeg;base64,abc" }),
      makeTrack({ id: "3", title: "Track A", localFolder: "Musica Offline", coverUrl: null }),
    ]);

    expect(groups).toHaveLength(2);
    expect(groups[0].name).toBe("Musica Offline");
    expect(groups[0].tracks.map((t) => t.id)).toEqual(["3"]);
    expect(groups[1].name).toBe("Rock");
    expect(groups[1].tracks.map((t) => t.id)).toEqual(["1", "2"]);
    expect(groups[1].coverUrl).toBe("data:image/jpeg;base64,abc");
  });
});
