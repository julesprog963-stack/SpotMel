import { describe, expect, it } from "vitest";
import { hydrateLocalLibrary } from "./api";
import type { Track } from "./types";

describe("hydrateLocalLibrary", () => {
  it("resolves deduplicated cover refs into shared string references", () => {
    const sharedCover = "data:image/jpeg;base64,/9j/4AAQSkZJRg==";
    const tracks: Track[] = [
      {
        id: "/m/1.flac",
        provider: "local",
        title: "One",
        artists: [{ id: "", name: "A" }],
        album: { id: "Alb", name: "Alb", coverUrl: null },
        durationMs: 1000,
        coverUrl: "cvr:abc123",
        isrc: null,
        explicit: false,
        externalUri: null,
        localPath: "/m/1.flac",
        localFolder: "Alb",
        ytVideoId: null,
      },
      {
        id: "/m/2.flac",
        provider: "local",
        title: "Two",
        artists: [{ id: "", name: "A" }],
        album: { id: "Alb", name: "Alb", coverUrl: null },
        durationMs: 1000,
        coverUrl: "cvr:abc123",
        isrc: null,
        explicit: false,
        externalUri: null,
        localPath: "/m/2.flac",
        localFolder: "Alb",
        ytVideoId: null,
      },
    ];

    const out = hydrateLocalLibrary({
      tracks,
      covers: { "cvr:abc123": sharedCover },
    });

    expect(out[0].coverUrl).toBe(sharedCover);
    expect(out[1].coverUrl).toBe(sharedCover);
    expect(Object.is(out[0].coverUrl, out[1].coverUrl)).toBe(true);
    expect(out[0].album?.coverUrl).toBeNull();
  });
});
