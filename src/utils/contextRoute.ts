import type { RouteView } from "../store/useSpotMelStore";
import type { MetadataProviderId, PlaylistSummary, Track } from "../types";

function parseProviderPrefix(
  raw: string,
  fallback: MetadataProviderId,
): { provider: MetadataProviderId; id: string } {
  if (raw.startsWith("spotify:")) {
    return { provider: "spotify", id: raw.slice("spotify:".length) };
  }
  if (raw.startsWith("ytmusic:")) {
    return { provider: "ytmusic", id: raw.slice("ytmusic:".length) };
  }
  if (raw.startsWith("local:")) {
    return { provider: "local", id: raw.slice("local:".length) };
  }
  return { provider: fallback, id: raw };
}

export function resolveContextRoute(
  contextUri: string | null | undefined,
  track: Track | null,
  playlists: PlaylistSummary[],
  fallbackProvider: MetadataProviderId = "ytmusic",
): RouteView | null {
  const uri = contextUri?.trim() ?? "";

  if (uri === "liked") {
    return { page: "liked" };
  }
  if (uri === "radio-matalo") {
    return { page: "radioMatalo" };
  }
  if (uri === "downloads") {
    return { page: "downloads" };
  }
  if (uri === "localFiles") {
    return { page: "localFiles" };
  }
  if (uri.startsWith("localFolder:")) {
    const folder = uri.slice("localFolder:".length).trim();
    return folder ? { page: "localFiles", folder } : { page: "localFiles" };
  }
  if (uri.startsWith("playlist:")) {
    const rest = uri.slice("playlist:".length);
    if (!rest) return null;
    if (
      rest.startsWith("spotify:") ||
      rest.startsWith("ytmusic:") ||
      rest.startsWith("local:")
    ) {
      const { provider, id } = parseProviderPrefix(rest, fallbackProvider);
      return id ? { page: "playlist", provider, id } : null;
    }
    const matched = playlists.find((p) => p.id === rest);
    const provider = matched?.provider ?? fallbackProvider;
    return { page: "playlist", provider, id: rest };
  }
  if (uri.startsWith("album:")) {
    const rest = uri.slice("album:".length);
    if (!rest) return null;
    const defaultProv =
      track?.provider && track.provider !== "local" ? track.provider : fallbackProvider;
    const { provider, id } = parseProviderPrefix(rest, defaultProv);
    return id ? { page: "album", provider, id } : null;
  }
  if (uri.startsWith("artist:")) {
    const rest = uri.slice("artist:".length);
    if (!rest) return null;
    const defaultProv =
      track?.provider && track.provider !== "local" ? track.provider : fallbackProvider;
    const { provider, id } = parseProviderPrefix(rest, defaultProv);
    return id ? { page: "artist", provider, id } : null;
  }

  if (track?.album?.id && track.provider !== "local") {
    return { page: "album", provider: track.provider, id: track.album.id };
  }

  return null;
}
