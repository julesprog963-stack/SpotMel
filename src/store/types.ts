import type { LanguagePref, ResolvedLanguage } from "../i18n";
import type {
  AlbumDetail,
  AppSettings,
  ArtistDetail,
  AudioMatchCandidate,
  BrowseSection,
  DownloadEntry,
  EnvDiagnostics,
  GoogleSyncStatus,
  MetadataProviderId,
  Mp3SkinId,
  PlayerMode,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  SearchResult,
  ThemeStyle,
  Track,
  UpdateInfo,
} from "../types";
import type {
  CustomBackgroundGroup,
  CustomBackgroundItem,
} from "../utils/customBackgrounds";

export type RouteView =
  | { page: "home" }
  | { page: "search"; query: string }
  | { page: "library" }
  | { page: "liked" }
  | { page: "playlist"; provider: MetadataProviderId; id: string }
  | { page: "album"; provider: MetadataProviderId; id: string }
  | { page: "artist"; provider: MetadataProviderId; id: string }
  | { page: "lyrics" }
  | { page: "downloads" }
  | { page: "localFiles"; folder?: string }
  | { page: "radioMatalo" }
  | { page: "profile" }
  | { page: "settings" };

export type RightPanelTab = "queue" | "nowPlaying" | "jam" | null;
export type LibraryFilter = "all" | "playlists" | "offline";
export type PixelSceneThemeId = "nocturno" | "antros" | "playero" | "folkloriko" | "custom";
export type PixelSceneId =
  | "auto"
  | `custom:${string}`
  | `custom-screen:${string}`
  | `custom-slide:${string}`
  | "lake"
  | "rain"
  | "mountains"
  | "station"
  | "lighthouse"
  | "rooftop"
  | "club_laser"
  | "club_dj"
  | "club_bar"
  | "club_rooftop"
  | "club_arcade"
  | "club_alley"
  | "beach_sunset"
  | "beach_bonfire"
  | "beach_pier"
  | "beach_palapa"
  | "beach_biolum"
  | "beach_boardwalk"
  | "folk_plaza"
  | "folk_altar"
  | "folk_callejon"
  | "folk_trajinera"
  | "folk_hacienda"
  | "folk_feria";
export type SceneIntensity = "low" | "medium" | "high";

export interface DragPayload {
  kind: "tracks" | "queue_item";
  tracks: Track[];
  queueUid?: string;
}

export interface SpotMelStore {
  initialized: boolean;
  diagnostics: EnvDiagnostics | null;
  settings: AppSettings | null;
  player: PlayerStateSnapshot | null;

  history: RouteView[];
  historyIndex: number;

  rightPanel: RightPanelTab;
  sidebarCompact: boolean;
  libraryFilter: LibraryFilter;
  librarySearch: string;
  libraryViewMode: "list" | "grid";
  mobileNowPlayingOpen: boolean;
  mobileDrawerOpen: boolean;
  mobileCreateOpen: boolean;
  sceneDrawerOpen: boolean;
  skinDrawerOpen: boolean;
  pixelScene: PixelSceneId;
  sceneTheme: PixelSceneThemeId;
  sceneOpacity: number;
  customGroups: CustomBackgroundGroup[];
  customBackgrounds: CustomBackgroundItem[];
  activeCustomGroupId: string;
  customSlideIntervalSec: number;
  playerMode: PlayerMode;
  mp3Skin: Mp3SkinId;
  themeStyle: ThemeStyle;
  languagePref: LanguagePref;
  language: ResolvedLanguage;
  networkOffline: boolean;

  homeSections: BrowseSection[];
  homeLoading: boolean;
  playlists: PlaylistSummary[];
  likedTracks: Track[];
  likedKeys: Set<string>;
  likedSigs: Set<string>;
  downloads: DownloadEntry[];
  syncedCollections: string[];
  localTracks: Track[];
  recentSearches: string[];

  searchQuery: string;
  searchResult: SearchResult | null;
  searchLoading: boolean;

  activePlaylist: PlaylistDetail | null;
  activeAlbum: AlbumDetail | null;
  activeArtist: ArtistDetail | null;
  detailLoading: boolean;

  dragPayload: DragPayload | null;
  sourcePickerTrack: Track | null;
  sourceCandidates: AudioMatchCandidate[];
  sourceLoading: boolean;

  createPlaylistModal: { open: boolean; seedTracks: Track[] };
  addToPlaylistTrack: Track | null;
  shareTrack: Track | null;
  updateInfo: UpdateInfo | null;
  updateModalOpen: boolean;
  checkingUpdate: boolean;
  lastUpdateCheckAt: number;
  lastUpdateCheckOk: boolean;
  toast: string | null;
  googleSyncStatus: GoogleSyncStatus | null;
  welcomeDone: boolean;

  bootstrap: () => Promise<void>;
  refreshHome: () => Promise<void>;
  refreshLibrary: () => Promise<void>;
  refreshDownloads: () => Promise<void>;
  setPlayerState: (snap: PlayerStateSnapshot) => void;
  setPositionMs: (pos: number) => void;
  setDownloads: (entries: DownloadEntry[]) => void;
  upsertDownloadEntries: (entries: DownloadEntry[]) => void;

  navigate: (view: RouteView) => void;
  goBack: () => void;
  goForward: () => void;
  setRightPanel: (tab: RightPanelTab) => void;
  toggleRightPanel: (tab: Exclude<RightPanelTab, null>) => void;
  setSidebarCompact: (compact: boolean) => void;
  setLibraryFilter: (filter: LibraryFilter) => void;
  setLibrarySearch: (q: string) => void;
  setLibraryViewMode: (mode: "list" | "grid") => void;
  setMobileNowPlayingOpen: (open: boolean) => void;
  setMobileDrawerOpen: (open: boolean) => void;
  setMobileCreateOpen: (open: boolean) => void;
  setSceneDrawerOpen: (open: boolean) => void;
  setSkinDrawerOpen: (open: boolean) => void;
  setPixelScene: (scene: PixelSceneId) => void;
  setSceneTheme: (theme: PixelSceneThemeId) => void;
  setSceneOpacity: (opacity: number) => void;
  setActiveCustomGroupId: (groupId: string) => void;
  setCustomSlideIntervalSec: (secs: number) => void;
  createCustomGroup: (name: string) => Promise<CustomBackgroundGroup>;
  deleteCustomGroup: (groupId: string) => Promise<void>;
  uploadCustomBackgrounds: (files: FileList | File[], groupId?: string) => Promise<number>;
  removeCustomBackground: (id: string) => Promise<void>;
  setPlayerMode: (mode: PlayerMode) => void;
  setMp3Skin: (skin: Mp3SkinId) => void;
  setThemeStyle: (style: ThemeStyle) => Promise<void>;
  toggleThemeStyle: () => Promise<void>;
  setLanguagePref: (pref: LanguagePref) => void;
  setNetworkOffline: (offline: boolean) => void;

  switchProvider: (provider: MetadataProviderId) => Promise<void>;
  runSearch: (query: string) => Promise<void>;
  openExternalMusicUrl: (rawUrl: string) => Promise<boolean>;
  toggleLike: (track: Track) => Promise<void>;
  openSourcePicker: (track: Track) => Promise<void>;
  closeSourcePicker: () => void;
  selectAudioSource: (candidate: AudioMatchCandidate) => Promise<void>;

  openCreatePlaylist: (seedTracks?: Track[]) => void;
  closeCreatePlaylist: () => void;
  submitCreatePlaylist: (name: string, useSpotify: boolean) => Promise<void>;
  setAddToPlaylistTrack: (track: Track | null) => void;
  setShareTrack: (track: Track | null) => void;
  setDragPayload: (payload: DragPayload | null) => void;
  checkForUpdates: (manual?: boolean) => Promise<void>;
  maybeAutoCheckUpdates: () => void;
  openUpdateModal: () => void;
  closeUpdateModal: (skipThisVersion?: boolean) => void;
  showToast: (msg: string) => void;
  setGoogleSyncStatus: (status: GoogleSyncStatus | null) => void;
  completeWelcome: () => void;
}

export type StoreSet = (
  partial:
    | SpotMelStore
    | Partial<SpotMelStore>
    | ((state: SpotMelStore) => SpotMelStore | Partial<SpotMelStore>),
) => void;

export type StoreGet = () => SpotMelStore;
