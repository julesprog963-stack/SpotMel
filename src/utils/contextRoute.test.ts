import { describe, expect, it } from "vitest";
import type { PlaylistSummary, Track } from "../types";
import { resolveContextRoute } from "./contextRoute";

const samplePlaylists: PlaylistSummary[] = [
  {
    id: "pl_sp_1",
    provider: "spotify",
    name: "Rock en Español",
    description: null,
    owner: "Jules",
    coverUrl: null,
    trackCount: 12,
    isLocal: false,
  },
  {
    id: "pl_loc_1",
    provider: "local",
    name: "Favoritas Locales",
    description: null,
    owner: null,
    coverUrl: null,
    trackCount: 5,
    isLocal: true,
  },
];

const sampleTrack: Track = {
  id: "trk1",
  provider: "spotify",
  title: "Mujer Amante",
  artists: [{ id: "ar1", name: "Rata Blanca" }],
  album: { id: "alb1", name: "Magos, Espadas y Rosas", coverUrl: null },
  durationMs: 360_000,
  coverUrl: null,
  isrc: null,
  explicit: false,
  externalUri: null,
  localPath: null,
  ytVideoId: null,
};

describe("resolveContextRoute", () => {
  it("resolves liked, downloads, and local folder contexts", () => {
    expect(resolveContextRoute("liked", sampleTrack, samplePlaylists)).toEqual({ page: "liked" });
    expect(resolveContextRoute("radio-matalo", sampleTrack, samplePlaylists)).toEqual({
      page: "radioMatalo",
    });
    expect(resolveContextRoute("downloads", sampleTrack, samplePlaylists)).toEqual({
      page: "downloads",
    });
    expect(resolveContextRoute("localFiles", sampleTrack, samplePlaylists)).toEqual({
      page: "localFiles",
    });
    expect(resolveContextRoute("localFolder:Musica Offline", sampleTrack, samplePlaylists)).toEqual({
      page: "localFiles",
      folder: "Musica Offline",
    });
  });

  it("resolves playlist URIs with or without explicit provider prefix", () => {
    expect(resolveContextRoute("playlist:spotify:pl_sp_1", sampleTrack, samplePlaylists)).toEqual({
      page: "playlist",
      provider: "spotify",
      id: "pl_sp_1",
    });
    expect(resolveContextRoute("playlist:pl_loc_1", sampleTrack, samplePlaylists)).toEqual({
      page: "playlist",
      provider: "local",
      id: "pl_loc_1",
    });
    expect(
      resolveContextRoute("playlist:unknown_id", sampleTrack, samplePlaylists, "spotify"),
    ).toEqual({
      page: "playlist",
      provider: "spotify",
      id: "unknown_id",
    });
  });

  it("resolves album URIs and falls back to active track album when contextUri is missing", () => {
    expect(resolveContextRoute("album:ytmusic:MPREb_123", sampleTrack, samplePlaylists)).toEqual({
      page: "album",
      provider: "ytmusic",
      id: "MPREb_123",
    });
    expect(resolveContextRoute("album:alb99", sampleTrack, samplePlaylists)).toEqual({
      page: "album",
      provider: "spotify",
      id: "alb99",
    });
    expect(resolveContextRoute(null, sampleTrack, samplePlaylists)).toEqual({
      page: "album",
      provider: "spotify",
      id: "alb1",
    });
  });
});
