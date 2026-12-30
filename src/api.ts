import { invoke } from "@tauri-apps/api/core";
import { parseLanguagePref, resolveLanguage, translate, type ResolvedLanguage } from "./i18n";
import type {
  AlbumDetail,
  AppSettings,
  ArtistDetail,
  AudioMatchCandidate,
  BrowseSection,
  DownloadEntry,
  EnvDiagnostics,
  ExternalOpenResult,
  JamState,
  LyricsData,
  LyricsTranslation,
  MetadataProviderId,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  ProfileStats,
  RadioMataloStation,
  RadioMataloVibe,
  SearchResult,
  ShuffleMode,
  SpotifyUserProfile,
  StatsRange,
  Track,
  UpdateInfo,
} from "./types";

export interface LocalLibraryPayload {
  tracks: Track[];
  covers: Record<string, string>;
}

/** Resolve deduplicated `cvr:<hash>` artwork refs back into shared JS string references. */
export function hydrateLocalLibrary(payload: LocalLibraryPayload): Track[] {
  const { tracks, covers } = payload;
  if (!covers || Object.keys(covers).length === 0) return tracks;
  return tracks.map((t) => {
    const resolvedCover = t.coverUrl ? (covers[t.coverUrl] ?? t.coverUrl) : null;
    const resolvedAlbumCover = t.album?.coverUrl
      ? (covers[t.album.coverUrl] ?? t.album.coverUrl)
      : null;
    const coverChanged = resolvedCover !== t.coverUrl;
    const albumChanged = t.album != null && resolvedAlbumCover !== t.album.coverUrl;
    if (!coverChanged && !albumChanged) return t;
    return {
      ...t,
      coverUrl: resolvedCover,
      album: albumChanged && t.album ? { ...t.album, coverUrl: resolvedAlbumCover } : t.album,
    };
  });
}

export const api = {
  checkEnvironment: () => invoke<EnvDiagnostics>("check_environment"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (patch: Partial<AppSettings>) =>
    invoke<AppSettings>("update_settings", patch),
  updateLocalProfile: (params: {
    name?: string | null;
    bio?: string | null;
    avatarDataUrl?: string | null;
    clearAvatar?: boolean;
  }) =>
    invoke<AppSettings>("update_local_profile", {
      name: params.name ?? null,
      bio: params.bio ?? null,
      avatarDataUrl: params.avatarDataUrl ?? null,
      clearAvatar: params.clearAvatar ?? false,
    }),
  getProfileStats: (range: StatsRange) =>
    invoke<ProfileStats>("get_profile_stats", { range }),
  recordUsageEvent: (kind: "mp3_skin" | "scene" | "theme", value: string) =>
    invoke<void>("record_usage_event", { kind, value }),

  startSpotifyLogin: () => invoke<SpotifyUserProfile | null>("start_spotify_login"),
  completeSpotifyCookie: (spDc?: string) =>
    invoke<SpotifyUserProfile>("complete_spotify_cookie", { spDc: spDc ?? null }),
  completeSpotifyCallback: (code?: string) =>
    invoke<SpotifyUserProfile>("complete_spotify_callback", { code: code ?? null }),
  logoutSpotify: () => invoke<void>("logout_spotify"),

  startYtMusicLogin: () => invoke<SpotifyUserProfile | null>("start_ytmusic_login"),
  completeYtMusicCookie: (rawCookie?: string) =>
    invoke<SpotifyUserProfile>("complete_ytmusic_cookie", { rawCookie: rawCookie ?? null }),
  logoutYtMusic: () => invoke<void>("logout_ytmusic"),

  getHomeFeed: (provider: MetadataProviderId) =>
    invoke<BrowseSection[]>("get_home_feed", { provider }),
  getRadioMatalo: (vibe?: RadioMataloVibe, forceRefresh?: boolean) =>
    invoke<RadioMataloStation>("get_radio_matalo", {
      vibe: vibe ?? "mix",
      forceRefresh: forceRefresh ?? false,
    }),
  dismissRadioTrack: (trackKey: string) =>
    invoke<void>("dismiss_radio_track", { trackKey }),
  searchMusic: (provider: MetadataProviderId, query: string) =>
    invoke<SearchResult>("search_music", { provider, query }),
  listRecentSearches: () => invoke<string[]>("list_recent_searches"),
  clearRecentSearches: () => invoke<void>("clear_recent_searches"),

  getLibraryPlaylists: (provider: MetadataProviderId) =>
    invoke<PlaylistSummary[]>("get_library_playlists", { provider }),
  getPlaylistDetail: (provider: MetadataProviderId, id: string) =>
    invoke<PlaylistDetail>("get_playlist_detail", { provider, id }),
  createPlaylist: (name: string, tracks: Track[], useSpotify: boolean) =>
    invoke<PlaylistDetail>("create_playlist", { name, tracks, useSpotify }),
  addTracksToPlaylist: (
    provider: MetadataProviderId,
    playlistId: string,
    tracks: Track[],
  ) =>
    invoke<void>("add_tracks_to_playlist", { provider, playlistId, tracks }),
  deleteLocalPlaylist: (id: string) =>
    invoke<void>("delete_local_playlist", { id }),

  getLikedSongs: (provider: MetadataProviderId) =>
    invoke<Track[]>("get_liked_songs", { provider }),
  toggleLikeTrack: (track: Track) =>
    invoke<boolean>("toggle_like_track", { track }),
  addTracksToLiked: (tracks: Track[]) =>
    invoke<number>("add_tracks_to_liked", { tracks }),
  checkLocalLikes: (trackKeys: string[]) =>
    invoke<boolean[]>("check_local_likes", { trackKeys }),

  getAlbumDetail: (provider: MetadataProviderId, id: string) =>
    invoke<AlbumDetail>("get_album_detail", { provider, id }),
  getArtistDetail: (provider: MetadataProviderId, id: string) =>
    invoke<ArtistDetail>("get_artist_detail", { provider, id }),

  getPlayerState: () => invoke<PlayerStateSnapshot>("get_player_state"),
  playContext: (
    tracks: Track[],
    startIndex: number,
    contextLabel?: string,
    contextUri?: string,
    forceShuffle?: ShuffleMode,
  ) =>
    invoke<PlayerStateSnapshot>("play_context", {
      tracks,
      startIndex,
      contextLabel: contextLabel ?? null,
      contextUri: contextUri ?? null,
      forceShuffle: forceShuffle ?? null,
    }),
  addToQueue: (tracks: Track[]) =>
    invoke<PlayerStateSnapshot>("add_to_queue", { tracks }),
  playNext: (tracks: Track[]) =>
    invoke<PlayerStateSnapshot>("play_next", { tracks }),
  insertIntoQueue: (
    tracks: Track[],
    targetUid: string | null,
    after: boolean,
  ) =>
    invoke<PlayerStateSnapshot>("insert_into_queue", {
      tracks,
      targetUid,
      after,
    }),
  reorderQueue: (fromUid: string, targetUid: string, after: boolean) =>
    invoke<PlayerStateSnapshot>("reorder_queue", {
      fromUid,
      targetUid,
      after,
    }),
  removeFromQueue: (uid: string) =>
    invoke<PlayerStateSnapshot>("remove_from_queue", { uid }),
  undoRemoveRecommendation: () =>
    invoke<PlayerStateSnapshot>("undo_remove_recommendation"),
  clearNextInQueue: () =>
    invoke<PlayerStateSnapshot>("clear_next_in_queue"),
  jumpToQueueItem: (uid: string) =>
    invoke<PlayerStateSnapshot>("jump_to_queue_item", { uid }),
  togglePlayPause: () => invoke<PlayerStateSnapshot>("toggle_play_pause"),
  nextTrack: () => invoke<PlayerStateSnapshot>("next_track"),
  previousTrack: () => invoke<PlayerStateSnapshot>("previous_track"),
  seekTrack: (positionMs: number) =>
    invoke<PlayerStateSnapshot>("seek_track", { positionMs }),
  setVolume: (volume: number) =>
    invoke<PlayerStateSnapshot>("set_volume", { volume }),
  setVolumeFast: (volume: number) =>
    invoke<number>("set_volume_fast", { volume }),
  savePlaybackPosition: () => invoke<void>("save_playback_position"),
  toggleMute: () => invoke<PlayerStateSnapshot>("toggle_mute"),
  cycleShuffle: () => invoke<PlayerStateSnapshot>("cycle_shuffle"),
  setShuffleMode: (mode: ShuffleMode) =>
    invoke<PlayerStateSnapshot>("set_shuffle_mode", { mode }),
  cycleRepeat: () => invoke<PlayerStateSnapshot>("cycle_repeat"),
  setSleepTimer: (minutes: number | null, afterCurrent: boolean) =>
    invoke<void>("set_sleep_timer", { minutes, afterCurrent }),

  searchAudioAlternatives: (track: Track) =>
    invoke<AudioMatchCandidate[]>("search_audio_alternatives", { track }),
  pinAudioSource: (track: Track, candidate: AudioMatchCandidate) =>
    invoke<PlayerStateSnapshot>("pin_audio_source", { track, candidate }),

  getLyrics: (track: Track) => invoke<LyricsData>("get_lyrics", { track }),
  translateLyrics: (track: Track, targetLang: string, lines: string[]) =>
    invoke<LyricsTranslation>("translate_lyrics", { track, targetLang, lines }),
  downloadTracks: (tracks: Track[]) =>
    invoke<void>("download_tracks", { tracks }),
  listDownloads: () => invoke<DownloadEntry[]>("list_downloads"),
  deleteDownload: (trackKey: string) =>
    invoke<void>("delete_download", { trackKey }),
  toggleCollectionSync: (
    collectionKey: string,
    synced: boolean,
    tracks: Track[],
  ) =>
    invoke<string[]>("toggle_collection_sync", {
      collectionKey,
      synced,
      tracks,
    }),
  listSyncedCollections: () => invoke<string[]>("list_synced_collections"),
  scanLocalFiles: () =>
    invoke<{ tracks: Track[]; covers: Record<string, string> }>("scan_local_files").then(
      hydrateLocalLibrary,
    ),
  listLocalFiles: () =>
    invoke<{ tracks: Track[]; covers: Record<string, string> }>("list_local_files").then(
      hydrateLocalLibrary,
    ),
  requestLocalAudioPermission: () => invoke<boolean>("request_local_audio_permission"),
  pickLocalMusicDir: () => invoke<string | null>("pick_local_music_dir"),
  updateYtDlp: () => invoke<string>("update_yt_dlp"),

  startJamHost: (displayName?: string) =>
    invoke<JamState>("start_jam_host", { displayName: displayName ?? null }),
  joinJamRoom: (serverUrl: string, roomCode: string, displayName?: string) =>
    invoke<JamState>("join_jam_room", {
      serverUrl,
      roomCode,
      displayName: displayName ?? null,
    }),
  kickJamParticipant: (participantId: string) =>
    invoke<JamState>("kick_jam_participant", { participantId }),
  leaveJam: () => invoke<JamState>("leave_jam"),

  checkAppUpdate: () => invoke<UpdateInfo>("check_app_update"),
  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),
  takePendingExternalUrl: () => invoke<string | null>("take_pending_external_url"),
  openExternalUrl: (url: string) => invoke<ExternalOpenResult>("open_external_url", { url }),
  shareTrackNative: (title: string, text: string, pngBase64: string | null) =>
    invoke<boolean>("share_track_native", { title, text, pngBase64 }),
  resolveSpotifyShareUrl: (track: Track) =>
    invoke<string>("resolve_spotify_share_url", { track }),
  openTrackInSpotify: (track: Track) =>
    invoke<string>("open_track_in_spotify", { track }),
  areSpotifyLinksEnabled: () =>
    invoke<boolean>("are_spotify_links_enabled"),
  openAndroidLinkSettings: () =>
    invoke<boolean>("open_android_link_settings"),
};

export function isExternalMusicUrl(raw: string): boolean {
  const s = raw.trim().toLowerCase();
  return (
    s.startsWith("spotify:") ||
    s.startsWith("spotmel:") ||
    /^https?:\/\/(open\.spotify\.com|spotify\.link|spoti\.fi|music\.youtube\.com|youtu\.be|(www\.)?youtube\.com\/(watch|playlist))\b/.test(
      s,
    )
  );
}

export function trackKey(t: Track): string {
  return `${t.provider}:${t.id}`;
}

export function stripAccentsLower(raw: string): string {
  return raw
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .trim();
}

const PURE_UPLOAD_NOISE_TOKENS = new Set([
  "official",
  "oficial",
  "video",
  "audio",
  "music",
  "musica",
  "lyrics",
  "lyric",
  "letra",
  "visualizer",
  "hd",
  "hq",
  "4k",
  "mv",
]);

export function normalizeMusicText(raw: string): string {
  const sanitize = (s: string) =>
    stripAccentsLower(s)
      .replace(/[^a-z0-9\s]/g, " ")
      .replace(/\s+/g, " ")
      .trim();

  const parenParts: string[] = [];
  const mainPart = raw.replace(/\(([^)]*)\)|\[([^\]]*)\]/g, (_m, p1?: string, p2?: string) => {
    const inner = (p1 ?? p2 ?? "").trim();
    if (inner) parenParts.push(inner);
    return " ";
  });

  const tokens = sanitize(mainPart).split(" ").filter(Boolean);
  // Keep version/edition qualifiers inside (...) or [...] (e.g. MTV Unplugged, Live, Remix, Demo)
  // while stripping pure upload noise (e.g. Official Video, Audio Oficial, Lyrics, HD, 4K).
  for (const part of parenParts) {
    const kept = sanitize(part)
      .split(" ")
      .filter((tok) => tok && !PURE_UPLOAD_NOISE_TOKENS.has(tok));
    tokens.push(...kept);
  }
  return tokens.join(" ");
}

export function trackSignature(track: {
  title?: string | null;
  artists?: { name: string }[];
  artist?: string | null;
}): string {
  const title = normalizeMusicText(track.title ?? "");
  if (!title) return "";
  const rawArtist = track.artists?.[0]?.name ?? track.artist ?? "";
  const artist = normalizeMusicText(rawArtist);
  return `${title}::${artist}`;
}

export function isTrackLiked(
  track: Track | null | undefined,
  likedKeys: Set<string>,
  likedSigs: Set<string>,
): boolean {
  if (!track) return false;
  if (likedKeys.has(trackKey(track))) return true;
  const sig = trackSignature(track);
  return Boolean(sig && likedSigs.has(sig));
}

export function formatDuration(ms: number): string {
  if (!ms || ms < 0) return "0:00";
  const totalSec = Math.floor(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function getActiveUiLanguage(): ResolvedLanguage {
  if (typeof window === "undefined") return "es";
  try {
    return resolveLanguage(parseLanguagePref(localStorage.getItem("spotmel-language")));
  } catch {
    return resolveLanguage("auto");
  }
}

export function friendlyError(
  raw: unknown,
  fallback?: string,
  lang: ResolvedLanguage = getActiveUiLanguage(),
): string {
  const effectiveFallback = fallback ?? translate(lang, "err.generic");
  const s = String(raw ?? "").trim();
  if (!s) return effectiveFallback;
  const low = s.toLowerCase();
  if (
    low.includes("error sending request") ||
    low.includes("dns") ||
    low.includes("resolve host") ||
    low.includes("no address associated") ||
    low.includes("network") ||
    low.includes("failed to lookup") ||
    low.includes("timed out") ||
    low.includes("connection refused") ||
    low.includes("sin conexión")
  ) {
    return translate(lang, "err.offline");
  }
  if (low.includes("rate-limit") || low.includes("429")) {
    return translate(lang, "err.rateLimit");
  }
  if (low.includes("403") || low.includes("forbidden")) {
    return translate(lang, "err.forbidden");
  }
  if (low.includes("401") || low.includes("caducada") || low.includes("expiró")) {
    return translate(lang, "err.authExpired");
  }
  if (low.includes("age_restricted") || low.includes("restricción de edad")) {
    return translate(lang, "err.ageRestricted");
  }
  if (low.includes("no está descargada") || low.includes("offline")) {
    return translate(lang, "err.notDownloaded");
  }
  if (low.includes("http://") || low.includes("https://") || low.includes("newpipe") || low.includes("gql")) {
    return effectiveFallback;
  }
  return s.length > 110 ? effectiveFallback : s;
}

export const EQ_PRESETS: Record<string, number[]> = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  "Bass Boost": [6, 5, 4, 2, 0, 0, 0, 0, 1, 2],
  Vocal: [-2, -1, 0, 2, 4, 5, 4, 2, 0, -1],
  Rock: [4, 3, 1, 0, -1, 0, 2, 4, 4, 3],
  Electronic: [5, 4, 1, -1, -2, 0, 2, 3, 4, 5],
  Acoustic: [3, 2, 1, 0, 1, 2, 3, 2, 2, 1],
};
