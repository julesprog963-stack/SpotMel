export type MetadataProviderId = "spotify" | "ytmusic" | "local";
export type ThemeStyle =
  | "blue"
  | "pink"
  | "emerald"
  | "amber"
  | "violet"
  | "silver"
  | "crimson"
  | "cyan"
  | "coral"
  | "lime"
  | "indigo"
  | "rosegold";
export type PlayerMode = "mp3" | "spotify";
export type Mp3SkinId =
  | "walkman"
  | "atomic"
  | "gameboy"
  | "classic"
  | "cyber"
  | "cassette"
  | "minimal"
  | "titanium";
export type ShuffleMode = "off" | "classic" | "fewer_repeats" | "smart_shuffle";
export type RepeatMode = "off" | "context" | "track";
export type PlaybackStatus = "stopped" | "loading" | "playing" | "paused" | "error";

export interface ArtistRef {
  id: string;
  name: string;
}

export interface AlbumRef {
  id: string;
  name: string;
  coverUrl: string | null;
}

export interface Track {
  id: string;
  provider: MetadataProviderId;
  title: string;
  artists: ArtistRef[];
  album: AlbumRef | null;
  durationMs: number;
  coverUrl: string | null;
  isrc: string | null;
  explicit: boolean;
  externalUri: string | null;
  localPath: string | null;
  localFolder?: string | null;
  ytVideoId: string | null;
}

export interface PlaylistSummary {
  id: string;
  provider: MetadataProviderId;
  name: string;
  description: string | null;
  owner: string | null;
  coverUrl: string | null;
  trackCount: number | null;
  isLocal: boolean;
}

export interface PlaylistDetail {
  summary: PlaylistSummary;
  tracks: Track[];
}

export interface AlbumSummary {
  id: string;
  provider: MetadataProviderId;
  title: string;
  artists: ArtistRef[];
  coverUrl: string | null;
  releaseDate: string | null;
}

export interface AlbumDetail {
  summary: AlbumSummary;
  tracks: Track[];
}

export interface ArtistSummary {
  id: string;
  provider: MetadataProviderId;
  name: string;
  coverUrl: string | null;
  subtitle: string | null;
}

export interface ArtistDetail {
  summary: ArtistSummary;
  topTracks: Track[];
  albums: AlbumSummary[];
}

export type BrowseCard =
  | { kind: "playlist"; item: PlaylistSummary }
  | { kind: "album"; item: AlbumSummary }
  | { kind: "artist"; item: ArtistSummary }
  | { kind: "track"; item: Track };

export interface BrowseSection {
  title: string;
  items: BrowseCard[];
}

export interface SearchResult {
  provider: MetadataProviderId;
  tracks: Track[];
  albums: AlbumSummary[];
  artists: ArtistSummary[];
  playlists: PlaylistSummary[];
}

export interface AudioMatchCandidate {
  videoId: string;
  title: string;
  uploader: string;
  durationMs: number;
  thumbnailUrl: string | null;
  confidence: number;
  isTopicChannel: boolean;
  userPinned: boolean;
}

export interface LyricLine {
  timeMs: number | null;
  text: string;
}

export interface LyricsData {
  synced: boolean;
  lines: LyricLine[];
  plain: string | null;
  source: string;
}

export interface LyricsTranslation {
  targetLang: string;
  detectedLang: string | null;
  sameLanguage: boolean;
  lines: (string | null)[];
  source: string;
}

export interface DownloadEntry {
  trackKey: string;
  provider: MetadataProviderId;
  trackId: string;
  title: string;
  artist: string;
  album: string | null;
  coverUrl: string | null;
  durationMs: number;
  filePath: string;
  format: string;
  fileSize: number;
  status: string;
  progress: number;
  createdAt: number;
}

export interface QueueItem {
  uid: string;
  track: Track;
  queuedBy: string | null;
  isSmartRec: boolean;
}

export interface JamParticipant {
  id: string;
  name: string;
  isHost: boolean;
}

export interface JamState {
  active: boolean;
  isHost: boolean;
  roomCode: string | null;
  connectUrl: string | null;
  displayName: string;
  participants: JamParticipant[];
}

export interface AppSettings {
  metadataProvider: MetadataProviderId;
  spotifyClientId: string;
  spotifyLoggedIn: boolean;
  spotifyUserName: string | null;
  spotifyUserImage: string | null;
  ytmusicLoggedIn: boolean;
  ytmusicUserName: string | null;
  ytmusicUserImage: string | null;
  localUserName: string | null;
  localUserBio: string | null;
  localUserAvatar: string | null;
  audioQuality: string;
  downloadDir: string;
  localMusicDirs: string[];
  offlineMode: boolean;
  autoDownloadLiked: boolean;
  downloadOnlyWifi: boolean;
  shufflePreference: ShuffleMode;
  autoplay: boolean;
  gapless: boolean;
  crossfadeSecs: number;
  normalizeVolume: boolean;
  minimizeToTray: boolean;
  eqPreset: string;
  eqBands: number[];
  themeStyle: ThemeStyle;
}

export interface PlayerStateSnapshot {
  seq?: number;
  currentTrack: Track | null;
  status: PlaybackStatus;
  positionMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  shuffleMode: ShuffleMode;
  repeatMode: RepeatMode;
  offlineMode: boolean;
  autoplay: boolean;
  gapless: boolean;
  crossfadeSecs: number;
  normalizeVolume: boolean;
  eqPreset: string;
  eqBands: number[];
  nextInQueue: QueueItem[];
  contextQueue: QueueItem[];
  history: QueueItem[];
  contextLabel: string | null;
  contextUri: string | null;
  activeSource: AudioMatchCandidate | null;
  jam: JamState;
  error: string | null;
}

export interface SpotifyUserProfile {
  id: string;
  displayName: string;
  imageUrl: string | null;
}

export type StatsRange = string;

export interface RankedTrackStat {
  track: Track;
  playCount: number;
}

export interface RankedArtistStat {
  name: string;
  playCount: number;
  coverUrl: string | null;
}

export interface RankedAlbumStat {
  name: string;
  artist: string;
  coverUrl: string | null;
  playCount: number;
}

export interface ProfileStats {
  range: StatsRange;
  totalPlays: number;
  totalMinutes: number;
  uniqueTracks: number;
  uniqueArtists: number;
  likedCount: number;
  downloadedCount: number;
  peakHour: number;
  activeDays: number;
  streakDays: number;
  vibeCode: "night_owl" | "early_bird" | "nonstop" | "explorer" | "chill" | string;
  topTracks: RankedTrackStat[];
  topArtists: RankedArtistStat[];
  topAlbums: RankedAlbumStat[];
  topMp3Skin: string | null;
  topMp3SkinCount: number;
  topBackdrop: string | null;
  topBackdropCount: number;
  topTheme: string | null;
  monthlyPlays: number[];
  availableMonths: string[];
}

export interface EnvDiagnostics {
  platform: string;
  ytDlpVersion: string | null;
  mpvAvailable: boolean;
  ffmpegAvailable: boolean;
  nodeAvailable: boolean;
  cacheDir: string;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  title: string;
  notes: string;
  highlights: string[];
  publishedAt: string | null;
  releaseUrl: string;
  downloadUrl: string;
  assetName: string | null;
  assetSizeBytes: number | null;
}

export interface ExternalOpenResult {
  kind: "track" | "album" | "playlist" | "artist" | "search" | string;
  provider: MetadataProviderId;
  id: string;
  title: string | null;
  subtitle: string | null;
  playerState: PlayerStateSnapshot | null;
}

export interface GoogleSyncStatus {
  connected: boolean;
  email: string | null;
  name: string | null;
  avatarUrl: string | null;
  autoSync: boolean;
  lastSyncAt: number | null;
  lastSyncDevice: string | null;
  hasRemoteBackup: boolean;
  remoteModifiedAt: string | null;
  clientId: string;
  hasClientSecret: boolean;
}

export interface BackupImportSummary {
  likedAdded: number;
  playlistsMerged: number;
  eventsAdded: number;
  matchesMerged: number;
  profileUpdated: boolean;
}

export type RadioMataloBucket = "favorite" | "deep_cut" | "new_artist" | "similar";
export type RadioMataloVibe = "mix" | "new" | "deep" | "chill";

export interface RadioMataloItem {
  track: Track;
  bucket: RadioMataloBucket;
  reasonCode: "fav" | "forgotten" | "deep_cut" | "new_artist" | "similar_to" | "mood" | string;
  reasonArg?: string | null;
}

export interface RadioMataloCounts {
  favorite: number;
  deepCut: number;
  newArtist: number;
  similar: number;
}

export interface RadioMataloStation {
  vibe: RadioMataloVibe;
  generatedAt: number;
  updatedAgoSecs: number;
  items: RadioMataloItem[];
  counts: RadioMataloCounts;
  offline: boolean;
  stale: boolean;
}
