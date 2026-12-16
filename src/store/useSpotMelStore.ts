import { useCallback } from "react";
import { create } from "zustand";
import { api, friendlyError, isExternalMusicUrl, trackKey, trackSignature } from "../api";
import {
  parseLanguagePref,
  resolveLanguage,
  translate,
  type I18nKey,
  type LanguagePref,
  type ResolvedLanguage,
} from "../i18n";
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
import {
  createCustomBackgroundGroupRecord,
  DEFAULT_CUSTOM_GROUP_ID,
  deleteCustomBackgroundGroupRecord,
  deleteCustomBackgroundRecord,
  loadCustomBackgroundData,
  revokeCustomBackgroundUrl,
  saveCustomBackgroundFiles,
  type CustomBackgroundGroup,
  type CustomBackgroundItem,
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

interface SpotMelStore {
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

function applyThemeDom(style: ThemeStyle) {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = style;
  }
  try {
    localStorage.setItem("spotmel-theme", style);
  } catch {
    // ignore
  }
}

export const APP_VERSION = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "1.0.17";

async function withTimeout<T>(promise: Promise<T>, ms: number, fallback: T): Promise<T> {
  return await Promise.race([
    promise,
    new Promise<T>((resolve) => window.setTimeout(() => resolve(fallback), ms)),
  ]);
}

function parseSemverTuple(raw: string): [number, number, number] | null {
  const clean = raw.trim().replace(/^[vV]/, "").split(/[-+]/)[0] ?? "";
  const parts = clean.split(".");
  const major = Number.parseInt(parts[0] ?? "", 10);
  const minor = Number.parseInt(parts[1] ?? "0", 10);
  const patch = Number.parseInt(parts[2] ?? "0", 10);
  if (!Number.isFinite(major) || !Number.isFinite(minor) || !Number.isFinite(patch)) {
    return null;
  }
  return [major, minor, patch];
}

function isNewerSemver(current: string, latest: string): boolean {
  const c = parseSemverTuple(current);
  const l = parseSemverTuple(latest);
  if (!c || !l) return false;
  if (l[0] !== c[0]) return l[0] > c[0];
  if (l[1] !== c[1]) return l[1] > c[1];
  return l[2] > c[2];
}

function readCachedPendingUpdate(): UpdateInfo | null {
  try {
    const raw = localStorage.getItem("spotmel-cached-update");
    if (!raw) return null;
    const info = JSON.parse(raw) as UpdateInfo;
    if (!info || !info.latestVersion || !isNewerSemver(APP_VERSION, info.latestVersion)) {
      localStorage.removeItem("spotmel-cached-update");
      return null;
    }
    const dismissed = localStorage.getItem("spotmel-dismissed-update");
    if (dismissed === info.latestVersion) return null;
    return {
      ...info,
      currentVersion: APP_VERSION,
      hasUpdate: true,
    };
  } catch {
    return null;
  }
}

const VALID_THEMES: ThemeStyle[] = [
  "blue",
  "pink",
  "emerald",
  "amber",
  "violet",
  "silver",
  "crimson",
  "cyan",
  "coral",
  "lime",
  "indigo",
  "rosegold",
];
const VALID_SKINS: Mp3SkinId[] = [
  "walkman",
  "atomic",
  "gameboy",
  "classic",
  "cyber",
  "cassette",
  "minimal",
  "titanium",
];

function parseTheme(raw: string | null | undefined): ThemeStyle {
  return VALID_THEMES.includes(raw as ThemeStyle) ? (raw as ThemeStyle) : "blue";
}

const initialTheme: ThemeStyle =
  typeof window !== "undefined" ? parseTheme(localStorage.getItem("spotmel-theme")) : "blue";
applyThemeDom(initialTheme);

const savedSkin = typeof window !== "undefined" ? localStorage.getItem("spotmel-mp3-skin") : null;
const initialSkin: Mp3SkinId = VALID_SKINS.includes(savedSkin as Mp3SkinId)
  ? (savedSkin as Mp3SkinId)
  : "walkman";

const VALID_SCENE_IDS: PixelSceneId[] = [
  "auto",
  "lake",
  "rain",
  "mountains",
  "station",
  "lighthouse",
  "rooftop",
  "club_laser",
  "club_dj",
  "club_bar",
  "club_rooftop",
  "club_arcade",
  "club_alley",
  "beach_sunset",
  "beach_bonfire",
  "beach_pier",
  "beach_palapa",
  "beach_biolum",
  "beach_boardwalk",
  "folk_plaza",
  "folk_altar",
  "folk_callejon",
  "folk_trajinera",
  "folk_hacienda",
  "folk_feria",
];

const VALID_SCENE_THEMES: PixelSceneThemeId[] = [
  "nocturno",
  "antros",
  "playero",
  "folkloriko",
  "custom",
];

function isValidPixelScene(raw: string | null): raw is PixelSceneId {
  if (!raw) return false;
  return (
    VALID_SCENE_IDS.includes(raw as PixelSceneId) ||
    raw.startsWith("custom:") ||
    raw.startsWith("custom-screen:") ||
    raw.startsWith("custom-slide:")
  );
}

const savedCustomGroupId =
  typeof window !== "undefined" ? localStorage.getItem("spotmel-custom-group") : null;
const initialCustomGroupId =
  savedCustomGroupId && savedCustomGroupId.trim() ? savedCustomGroupId.trim() : DEFAULT_CUSTOM_GROUP_ID;

const savedSlideSecRaw =
  typeof window !== "undefined" ? localStorage.getItem("spotmel-custom-slide-sec") : null;
const initialSlideSec =
  savedSlideSecRaw !== null && !Number.isNaN(Number(savedSlideSecRaw))
    ? Math.max(5, Math.min(120, Math.round(Number(savedSlideSecRaw))))
    : 12;

const savedScene = typeof window !== "undefined" ? localStorage.getItem("spotmel-pixel-scene") : null;
const initialScene: PixelSceneId = isValidPixelScene(savedScene)
  ? savedScene
  : "auto";

const savedSceneTheme = typeof window !== "undefined" ? localStorage.getItem("spotmel-scene-theme") : null;
const initialSceneTheme: PixelSceneThemeId = VALID_SCENE_THEMES.includes(savedSceneTheme as PixelSceneThemeId)
  ? (savedSceneTheme as PixelSceneThemeId)
  : "nocturno";

const savedPlayerMode = typeof window !== "undefined" ? localStorage.getItem("spotmel-player-mode") : null;
const initialPlayerMode: PlayerMode = savedPlayerMode === "spotify" ? "spotify" : "mp3";

const savedLangPref =
  typeof window !== "undefined" ? parseLanguagePref(localStorage.getItem("spotmel-language")) : "auto";
const initialLanguage: ResolvedLanguage = resolveLanguage(savedLangPref);
if (typeof document !== "undefined") {
  document.documentElement.lang = initialLanguage;
}

const savedOpacityRaw = typeof window !== "undefined" ? localStorage.getItem("spotmel-scene-opacity") : null;
const savedIntensityLegacy = typeof window !== "undefined" ? localStorage.getItem("spotmel-scene-intensity") : null;
const initialSceneOpacity: number =
  savedOpacityRaw !== null && !Number.isNaN(Number(savedOpacityRaw))
    ? Math.max(0, Math.min(100, Math.round(Number(savedOpacityRaw))))
    : savedIntensityLegacy === "low"
      ? 28
      : savedIntensityLegacy === "high"
        ? 88
        : 55;

export const useSpotMelStore = create<SpotMelStore>((set, get) => ({
  initialized: false,
  diagnostics: null,
  settings: null,
  player: null,

  history: [{ page: "home" }],
  historyIndex: 0,

  rightPanel: typeof window !== "undefined" && window.innerWidth <= 900 ? null : "queue",
  sidebarCompact: false,
  libraryFilter: "all",
  librarySearch: "",
  libraryViewMode: "list",
  mobileNowPlayingOpen: false,
  mobileDrawerOpen: false,
  mobileCreateOpen: false,
  sceneDrawerOpen: false,
  skinDrawerOpen: false,
  pixelScene: initialScene,
  sceneTheme: initialSceneTheme,
  sceneOpacity: initialSceneOpacity,
  customGroups: [],
  customBackgrounds: [],
  activeCustomGroupId: initialCustomGroupId,
  customSlideIntervalSec: initialSlideSec,
  playerMode: initialPlayerMode,
  mp3Skin: initialSkin,
  themeStyle: initialTheme,
  languagePref: savedLangPref,
  language: initialLanguage,
  networkOffline: typeof navigator !== "undefined" ? !navigator.onLine : false,

  homeSections: [],
  homeLoading: false,
  playlists: [],
  likedTracks: [],
  likedKeys: new Set(),
  likedSigs: new Set(),
  downloads: [],
  syncedCollections: [],
  localTracks: [],
  recentSearches: [],

  searchQuery: "",
  searchResult: null,
  searchLoading: false,

  activePlaylist: null,
  activeAlbum: null,
  activeArtist: null,
  detailLoading: false,

  dragPayload: null,
  sourcePickerTrack: null,
  sourceCandidates: [],
  sourceLoading: false,

  createPlaylistModal: { open: false, seedTracks: [] },
  addToPlaylistTrack: null,
  shareTrack: null,
  updateInfo: null,
  updateModalOpen: false,
  checkingUpdate: false,
  lastUpdateCheckAt: 0,
  lastUpdateCheckOk: false,
  toast: null,
  googleSyncStatus: null,
  welcomeDone:
    typeof window !== "undefined" &&
    (() => {
      try {
        return localStorage.getItem("spotmel-welcome-done-v1") === "1";
      } catch {
        return false;
      }
    })(),

  bootstrap: async () => {
    try {
      const settingsPromise = withTimeout<AppSettings | null>(
        api.getSettings().catch(() => null),
        3500,
        null,
      );
      const playerPromise = withTimeout<PlayerStateSnapshot | null>(
        api.getPlayerState().catch(() => null),
        3500,
        null,
      );
      const customBgPromise = withTimeout<{
        groups: CustomBackgroundGroup[];
        items: CustomBackgroundItem[];
      }>(
        loadCustomBackgroundData().catch(() => ({ groups: [], items: [] })),
        1500,
        { groups: [], items: [] },
      );

      const [settings, player, customBgData] = await Promise.all([
        settingsPromise,
        playerPromise,
        customBgPromise,
      ]);
      const syncedStyle: ThemeStyle = parseTheme(settings?.themeStyle ?? initialTheme);
      applyThemeDom(syncedStyle);
      const cachedUpdate = settings && !settings.offlineMode ? readCachedPendingUpdate() : null;
      const validActiveGroup =
        get().activeCustomGroupId === DEFAULT_CUSTOM_GROUP_ID ||
        customBgData.groups.some((g) => g.id === get().activeCustomGroupId)
          ? get().activeCustomGroupId
          : DEFAULT_CUSTOM_GROUP_ID;

      set({
        initialized: true,
        customGroups: customBgData.groups,
        customBackgrounds: customBgData.items,
        activeCustomGroupId: validActiveGroup,
        ...(settings ? { settings } : {}),
        ...(player ? { player } : {}),
        themeStyle: syncedStyle,
        ...(cachedUpdate ? { updateInfo: cachedUpdate, updateModalOpen: true } : {}),
      });

      if (settings && !settings.offlineMode) {
        void get().checkForUpdates(false);
      }

      // Hydrate heavier collections & local indexes after UI mounts so boot never freezes on splash
      void Promise.allSettled([
        api.checkEnvironment().then((diagnostics) => set({ diagnostics })),
        api.listDownloads().then((downloads) => set({ downloads })),
        api.listSyncedCollections().then((syncedCollections) => set({ syncedCollections })),
        api.listLocalFiles().then((localTracks) => set({ localTracks })),
        api.listRecentSearches().then((recentSearches) => set({ recentSearches })),
        get().refreshHome(),
        get().refreshLibrary(),
        api.recordUsageEvent("mp3_skin", get().mp3Skin),
        api.recordUsageEvent("scene", get().pixelScene),
        api.recordUsageEvent("theme", syncedStyle),
      ]);
    } catch (e) {
      get().showToast(translate(get().language, "app.initError", { err: String(e) }));
      set({ initialized: true });
    }
  },

  refreshHome: async () => {
    const settings = get().settings;
    if (!settings) return;
    if (typeof navigator !== "undefined" && !navigator.onLine) {
      set({ networkOffline: true });
    }
    set({ homeLoading: true });
    try {
      const sections = await api.getHomeFeed(settings.metadataProvider);
      const latestSettings = await api.getSettings().catch(() => settings);
      set({
        homeSections: sections,
        settings: latestSettings,
        homeLoading: false,
        networkOffline: typeof navigator !== "undefined" ? !navigator.onLine : false,
      });
    } catch (e) {
      const msg = String(e).toLowerCase();
      if (
        msg.includes("dns") ||
        msg.includes("resolve") ||
        msg.includes("network") ||
        msg.includes("connect") ||
        msg.includes("error sending request")
      ) {
        set({ homeLoading: false, networkOffline: true });
      } else {
        set({ homeLoading: false });
        get().showToast(friendlyError(e, translate(get().language, "store.refreshHomeErr"), get().language));
      }
    }
  },

  refreshLibrary: async () => {
    const settings = get().settings;
    if (!settings) return;
    try {
      const [playlists, likedTracks] = await Promise.all([
        api.getLibraryPlaylists(settings.metadataProvider),
        api.getLikedSongs(settings.metadataProvider),
      ]);
      const likedKeys = new Set(likedTracks.map(trackKey));
      const likedSigs = new Set(likedTracks.map(trackSignature).filter(Boolean));
      set({ playlists, likedTracks, likedKeys, likedSigs });
    } catch {
      // Ignore partial offline errors in library refresh
    }
  },

  refreshDownloads: async () => {
    const [downloads, syncedCollections] = await Promise.all([
      api.listDownloads(),
      api.listSyncedCollections(),
    ]);
    set({ downloads, syncedCollections });
  },

  setPlayerState: (player) =>
    set((s) => {
      const cur = s.player;
      if (
        cur &&
        typeof player.seq === "number" &&
        typeof cur.seq === "number" &&
        player.seq < cur.seq
      ) {
        return s;
      }
      return { player };
    }),
  setPositionMs: (positionMs) =>
    set((s) => (s.player ? { player: { ...s.player, positionMs } } : s)),
  setDownloads: (downloads) => set({ downloads }),
  upsertDownloadEntries: (entries) => {
    if (entries.length === 0) return;
    set((s) => {
      const map = new Map(s.downloads.map((d) => [d.trackKey, d]));
      for (const e of entries) {
        map.set(e.trackKey, e);
      }
      return { downloads: Array.from(map.values()) };
    });
  },

  navigate: (view) => {
    const { history, historyIndex } = get();
    const nextHistory = history.slice(0, historyIndex + 1);
    nextHistory.push(view);
    set({ history: nextHistory, historyIndex: nextHistory.length - 1 });

    if (view.page === "playlist") {
      set({ detailLoading: true, activePlaylist: null });
      api
        .getPlaylistDetail(view.provider, view.id)
        .then((activePlaylist) => set({ activePlaylist, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(friendlyError(e, translate(get().language, "store.openPlaylistErr"), get().language));
        });
    } else if (view.page === "album") {
      set({ detailLoading: true, activeAlbum: null });
      api
        .getAlbumDetail(view.provider, view.id)
        .then((activeAlbum) => set({ activeAlbum, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(friendlyError(e, translate(get().language, "store.openAlbumErr"), get().language));
        });
    } else if (view.page === "artist") {
      set({ detailLoading: true, activeArtist: null });
      api
        .getArtistDetail(view.provider, view.id)
        .then((activeArtist) => set({ activeArtist, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(friendlyError(e, translate(get().language, "store.openArtistErr"), get().language));
        });
    } else if (view.page === "liked") {
      get().refreshLibrary();
    } else if (view.page === "downloads") {
      get().refreshDownloads();
    }
  },

  goBack: () => {
    const { historyIndex } = get();
    if (historyIndex > 0) {
      set({ historyIndex: historyIndex - 1 });
    }
  },

  goForward: () => {
    const { history, historyIndex } = get();
    if (historyIndex < history.length - 1) {
      set({ historyIndex: historyIndex + 1 });
    }
  },

  setRightPanel: (rightPanel) => set({ rightPanel }),
  toggleRightPanel: (tab) =>
    set((s) => ({ rightPanel: s.rightPanel === tab ? null : tab })),
  setSidebarCompact: (sidebarCompact) => set({ sidebarCompact }),
  setLibraryFilter: (libraryFilter) => set({ libraryFilter }),
  setLibrarySearch: (librarySearch) => set({ librarySearch }),
  setLibraryViewMode: (libraryViewMode) => set({ libraryViewMode }),
  setMobileNowPlayingOpen: (mobileNowPlayingOpen) => set({ mobileNowPlayingOpen }),
  setMobileDrawerOpen: (mobileDrawerOpen) => set({ mobileDrawerOpen }),
  setMobileCreateOpen: (mobileCreateOpen) => set({ mobileCreateOpen }),
  setSceneDrawerOpen: (sceneDrawerOpen) => set({ sceneDrawerOpen }),
  setSkinDrawerOpen: (skinDrawerOpen) => set({ skinDrawerOpen }),
  setPixelScene: (pixelScene) => {
    try {
      localStorage.setItem("spotmel-pixel-scene", pixelScene);
    } catch {
      // ignore
    }
    set({ pixelScene });
    void api.recordUsageEvent("scene", pixelScene).catch(() => {});
  },
  setSceneTheme: (sceneTheme) => {
    try {
      localStorage.setItem("spotmel-scene-theme", sceneTheme);
    } catch {
      // ignore
    }
    set({ sceneTheme });
  },
  setSceneOpacity: (raw) => {
    const sceneOpacity = Math.max(0, Math.min(100, Math.round(raw)));
    try {
      localStorage.setItem("spotmel-scene-opacity", String(sceneOpacity));
    } catch {
      // ignore
    }
    set({ sceneOpacity });
  },
  setActiveCustomGroupId: (activeCustomGroupId) => {
    const clean = activeCustomGroupId.trim() || DEFAULT_CUSTOM_GROUP_ID;
    try {
      localStorage.setItem("spotmel-custom-group", clean);
    } catch {
      // ignore
    }
    set({ activeCustomGroupId: clean });
  },
  setCustomSlideIntervalSec: (raw) => {
    const customSlideIntervalSec = Math.max(5, Math.min(120, Math.round(raw)));
    try {
      localStorage.setItem("spotmel-custom-slide-sec", String(customSlideIntervalSec));
    } catch {
      // ignore
    }
    set({ customSlideIntervalSec });
  },
  createCustomGroup: async (name) => {
    const group = await createCustomBackgroundGroupRecord(name);
    const nextGroups = [...get().customGroups, group];
    try {
      localStorage.setItem("spotmel-custom-group", group.id);
    } catch {
      // ignore
    }
    set({ customGroups: nextGroups, activeCustomGroupId: group.id });
    return group;
  },
  deleteCustomGroup: async (groupId) => {
    if (!groupId || groupId === DEFAULT_CUSTOM_GROUP_ID) return;
    await deleteCustomBackgroundGroupRecord(groupId);
    const removedItems = get().customBackgrounds.filter((b) => b.groupId === groupId);
    for (const item of removedItems) {
      revokeCustomBackgroundUrl(item.url);
    }
    const remainingItems = get().customBackgrounds.filter((b) => b.groupId !== groupId);
    const remainingGroups = get().customGroups.filter((g) => g.id !== groupId);
    const curScene = get().pixelScene;
    const removedIds = new Set(removedItems.map((b) => b.id));
    const affectedScene =
      curScene === `custom-screen:${groupId}` ||
      curScene === `custom-slide:${groupId}` ||
      (curScene.startsWith("custom:") && removedIds.has(curScene.slice("custom:".length)));

    const nextActiveGroup =
      get().activeCustomGroupId === groupId ? DEFAULT_CUSTOM_GROUP_ID : get().activeCustomGroupId;
    try {
      localStorage.setItem("spotmel-custom-group", nextActiveGroup);
    } catch {
      // ignore
    }

    if (affectedScene) {
      try {
        localStorage.setItem("spotmel-pixel-scene", "auto");
        localStorage.setItem("spotmel-scene-theme", "nocturno");
      } catch {
        // ignore
      }
      set({
        customGroups: remainingGroups,
        customBackgrounds: remainingItems,
        activeCustomGroupId: nextActiveGroup,
        pixelScene: "auto",
        sceneTheme: "nocturno",
      });
      return;
    }

    set({
      customGroups: remainingGroups,
      customBackgrounds: remainingItems,
      activeCustomGroupId: nextActiveGroup,
    });
  },
  uploadCustomBackgrounds: async (files, groupId) => {
    const targetGroupId = groupId || get().activeCustomGroupId || DEFAULT_CUSTOM_GROUP_ID;
    const added = await saveCustomBackgroundFiles(files, targetGroupId);
    const nextList = [...added, ...get().customBackgrounds];
    const curScene = get().pixelScene;
    const keepGroupMode =
      curScene === `custom-screen:${targetGroupId}` ||
      curScene === `custom-slide:${targetGroupId}`;
    const nextScene: PixelSceneId = keepGroupMode ? curScene : `custom:${added[0].id}`;
    try {
      localStorage.setItem("spotmel-scene-theme", "custom");
      localStorage.setItem("spotmel-custom-group", targetGroupId);
      localStorage.setItem("spotmel-pixel-scene", nextScene);
    } catch {
      // ignore
    }
    set({
      customBackgrounds: nextList,
      sceneTheme: "custom",
      activeCustomGroupId: targetGroupId,
      pixelScene: nextScene,
    });
    return added.length;
  },
  removeCustomBackground: async (id) => {
    await deleteCustomBackgroundRecord(id);
    const current = get().customBackgrounds;
    const removed = current.find((item) => item.id === id);
    if (removed) {
      revokeCustomBackgroundUrl(removed.url);
    }
    const remaining = current.filter((item) => item.id !== id);
    const curScene = get().pixelScene;
    const wasSelected = curScene === `custom:${id}`;
    const removedGroupId = removed?.groupId || DEFAULT_CUSTOM_GROUP_ID;
    const groupRemaining = remaining.filter((b) => b.groupId === removedGroupId);
    const wasGroupModeNowEmpty =
      (curScene === `custom-screen:${removedGroupId}` ||
        curScene === `custom-slide:${removedGroupId}` ||
        (curScene === "auto" && get().sceneTheme === "custom")) &&
      groupRemaining.length === 0;

    if (wasSelected) {
      const nextSameGroup = groupRemaining[0] ?? remaining[0];
      const fallbackScene: PixelSceneId = nextSameGroup ? `custom:${nextSameGroup.id}` : "auto";
      const fallbackTheme: PixelSceneThemeId = nextSameGroup ? "custom" : "nocturno";
      try {
        localStorage.setItem("spotmel-pixel-scene", fallbackScene);
        localStorage.setItem("spotmel-scene-theme", fallbackTheme);
      } catch {
        // ignore
      }
      set({
        customBackgrounds: remaining,
        pixelScene: fallbackScene,
        sceneTheme: fallbackTheme,
      });
      return;
    }

    if (wasGroupModeNowEmpty) {
      try {
        localStorage.setItem("spotmel-pixel-scene", "auto");
        localStorage.setItem("spotmel-scene-theme", "nocturno");
      } catch {
        // ignore
      }
      set({ customBackgrounds: remaining, pixelScene: "auto", sceneTheme: "nocturno" });
      return;
    }

    set({ customBackgrounds: remaining });
  },
  setPlayerMode: (playerMode) => {
    try {
      localStorage.setItem("spotmel-player-mode", playerMode);
    } catch {
      // ignore
    }
    set({ playerMode });
  },
  setMp3Skin: (mp3Skin) => {
    try {
      localStorage.setItem("spotmel-mp3-skin", mp3Skin);
    } catch {
      // ignore
    }
    set({ mp3Skin });
    void api.recordUsageEvent("mp3_skin", mp3Skin).catch(() => {});
  },
  setThemeStyle: async (themeStyle) => {
    applyThemeDom(themeStyle);
    set({ themeStyle });
    void api.recordUsageEvent("theme", themeStyle).catch(() => {});
    try {
      const updated = await api.updateSettings({ themeStyle });
      set({ settings: updated });
    } catch {
      // keep optimistic UI theme
    }
  },
  toggleThemeStyle: async () => {
    const next: ThemeStyle = get().themeStyle === "blue" ? "pink" : "blue";
    await get().setThemeStyle(next);
    const themeLabel = translate(get().language, next === "blue" ? "set.themeTitle" : "set.themeTitle");
    void themeLabel;
    get().showToast(
      get().language === "en"
        ? next === "blue"
          ? "Blue theme active"
          : "Pink theme active"
        : next === "blue"
          ? "Estilo Azul activado"
          : "Estilo Rosa activado",
    );
  },
  setLanguagePref: (languagePref) => {
    const language = resolveLanguage(languagePref);
    try {
      localStorage.setItem("spotmel-language", languagePref);
    } catch {
      // ignore
    }
    if (typeof document !== "undefined") {
      document.documentElement.lang = language;
    }
    set({ languagePref, language });
  },
  setNetworkOffline: (networkOffline) => set({ networkOffline }),

  switchProvider: async (metadataProvider) => {
    const settings = await api.updateSettings({ metadataProvider });
    set({ settings });
    get().showToast(
      translate(get().language, "store.providerChanged", {
        name: metadataProvider === "spotify" ? "Spotify" : "YouTube Music",
      }),
    );
    await Promise.all([get().refreshHome(), get().refreshLibrary()]);
    const q = get().searchQuery.trim();
    if (q && get().history[get().historyIndex]?.page === "search") {
      await get().runSearch(q);
    }
  },

  runSearch: async (query) => {
    const q = query.trim();
    set({ searchQuery: query });
    if (!q) return;
    if (isExternalMusicUrl(q)) {
      await get().openExternalMusicUrl(q);
      return;
    }
    const provider = get().settings?.metadataProvider ?? "ytmusic";
    get().navigate({ page: "search", query: q });
    set({ searchLoading: true });
    try {
      const searchResult = await api.searchMusic(provider, q);
      const recentSearches = await api.listRecentSearches();
      set({ searchResult, recentSearches, searchLoading: false });
    } catch (e) {
      set({ searchLoading: false });
      get().showToast(
        friendlyError(e, translate(get().language, "store.searchOfflineFallback"), get().language),
      );
    }
  },

  openExternalMusicUrl: async (rawUrl) => {
    const url = rawUrl.trim();
    if (!url) return false;
    const lang = get().language;
    get().showToast(translate(lang, "ext.openingLink"));
    try {
      const res = await api.openExternalUrl(url);
      if (res.kind === "track" && res.playerState) {
        set({ player: res.playerState, mobileNowPlayingOpen: true });
        if (res.title) {
          get().showToast(translate(lang, "ext.playingTrack", { title: res.title }));
        }
        return true;
      }
      if (res.kind === "album" || res.kind === "playlist" || res.kind === "artist") {
        get().navigate({
          page: res.kind,
          provider: res.provider,
          id: res.id,
        });
        return true;
      }
      if (res.kind === "search" && res.id) {
        const provider = get().settings?.metadataProvider ?? "ytmusic";
        get().navigate({ page: "search", query: res.id });
        set({ searchQuery: res.id, searchLoading: true });
        try {
          const searchResult = await api.searchMusic(provider, res.id);
          const recentSearches = await api.listRecentSearches();
          set({ searchResult, recentSearches, searchLoading: false });
        } catch {
          set({ searchLoading: false });
        }
        return true;
      }
      return false;
    } catch (e) {
      get().showToast(friendlyError(e, translate(lang, "ext.openErr"), lang));
      return false;
    }
  },

  toggleLike: async (track) => {
    try {
      const likedNow = await api.toggleLikeTrack(track);
      const key = trackKey(track);
      const sig = trackSignature(track);
      set((s) => {
        let nextTracks = s.likedTracks;
        if (likedNow) {
          if (!nextTracks.some((t) => trackKey(t) === key || (sig && trackSignature(t) === sig))) {
            nextTracks = [track, ...nextTracks];
          }
        } else {
          nextTracks = nextTracks.filter(
            (t) => trackKey(t) !== key && (!sig || trackSignature(t) !== sig),
          );
        }
        return {
          likedTracks: nextTracks,
          likedKeys: new Set(nextTracks.map(trackKey)),
          likedSigs: new Set(nextTracks.map(trackSignature).filter(Boolean)),
        };
      });
      const lang = get().language;
      get().showToast(
        likedNow
          ? get().settings?.autoDownloadLiked
            ? translate(lang, "store.likeAddedAuto")
            : translate(lang, "store.likeAdded")
          : translate(lang, "store.likeRemoved"),
      );
    } catch (e) {
      get().showToast(translate(get().language, "store.likeError", { err: String(e) }));
    }
  },

  openSourcePicker: async (track) => {
    set({ sourcePickerTrack: track, sourceCandidates: [], sourceLoading: true });
    try {
      const sourceCandidates = await api.searchAudioAlternatives(track);
      set({ sourceCandidates, sourceLoading: false });
    } catch (e) {
      set({ sourceLoading: false });
      get().showToast(translate(get().language, "store.altError", { err: String(e) }));
    }
  },

  closeSourcePicker: () =>
    set({ sourcePickerTrack: null, sourceCandidates: [], sourceLoading: false }),

  selectAudioSource: async (candidate) => {
    const track = get().sourcePickerTrack;
    if (!track) return;
    set({ sourcePickerTrack: null });
    try {
      const snap = await api.pinAudioSource(track, candidate);
      set({ player: snap });
      get().showToast(translate(get().language, "store.sourcePinned", { title: candidate.title }));
    } catch (e) {
      get().showToast(translate(get().language, "store.sourceError", { err: String(e) }));
    }
  },

  openCreatePlaylist: (seedTracks = []) =>
    set({ createPlaylistModal: { open: true, seedTracks } }),
  closeCreatePlaylist: () =>
    set({ createPlaylistModal: { open: false, seedTracks: [] } }),
  submitCreatePlaylist: async (name, useSpotify) => {
    const seeds = get().createPlaylistModal.seedTracks;
    set({ createPlaylistModal: { open: false, seedTracks: [] } });
    try {
      const lang = get().language;
      const detail = await api.createPlaylist(
        name.trim() || translate(lang, "store.defaultPlaylistName"),
        seeds,
        useSpotify,
      );
      await get().refreshLibrary();
      get().navigate({
        page: "playlist",
        provider: detail.summary.provider,
        id: detail.summary.id,
      });
      get().showToast(translate(lang, "store.playlistCreated", { name: detail.summary.name }));
    } catch (e) {
      get().showToast(translate(get().language, "store.playlistCreateErr", { err: String(e) }));
    }
  },

  setAddToPlaylistTrack: (addToPlaylistTrack) => set({ addToPlaylistTrack }),
  setShareTrack: (shareTrack) => set({ shareTrack }),
  setDragPayload: (dragPayload) => set({ dragPayload }),
  checkForUpdates: async (manual = false) => {
    if (get().checkingUpdate) return;
    set({ checkingUpdate: true });
    try {
      const info = await api.checkAppUpdate();
      set({
        updateInfo: info,
        checkingUpdate: false,
        lastUpdateCheckAt: Date.now(),
        lastUpdateCheckOk: true,
      });
      if (info.hasUpdate) {
        try {
          localStorage.setItem("spotmel-cached-update", JSON.stringify(info));
        } catch {
          // ignore
        }
        let dismissed: string | null = null;
        try {
          dismissed = localStorage.getItem("spotmel-dismissed-update");
        } catch {
          dismissed = null;
        }
        if (manual || dismissed !== info.latestVersion) {
          set({ updateModalOpen: true });
        }
      } else {
        try {
          localStorage.removeItem("spotmel-cached-update");
        } catch {
          // ignore
        }
        if (manual) {
          get().showToast(translate(get().language, "upd.upToDate", { ver: info.currentVersion }));
        }
      }
    } catch (e) {
      set({
        checkingUpdate: false,
        lastUpdateCheckAt: Date.now(),
        lastUpdateCheckOk: false,
      });
      if (manual) {
        get().showToast(translate(get().language, "upd.checkError", { err: String(e) }));
      }
    }
  },
  maybeAutoCheckUpdates: () => {
    const {
      initialized,
      networkOffline,
      settings,
      checkingUpdate,
      lastUpdateCheckAt,
      lastUpdateCheckOk,
    } = get();
    if (!initialized || networkOffline || settings?.offlineMode || checkingUpdate) return;
    const elapsed = Date.now() - lastUpdateCheckAt;
    if (lastUpdateCheckAt === 0 || !lastUpdateCheckOk || elapsed >= 10 * 60_000) {
      void get().checkForUpdates(false);
    }
  },
  openUpdateModal: () => {
    if (get().updateInfo?.hasUpdate) {
      set({ updateModalOpen: true });
    }
  },
  closeUpdateModal: (skipThisVersion = false) => {
    const info = get().updateInfo;
    if (skipThisVersion && info?.latestVersion) {
      try {
        localStorage.setItem("spotmel-dismissed-update", info.latestVersion);
      } catch {
        // ignore
      }
    }
    set({ updateModalOpen: false });
  },
  showToast: (raw) => {
    const toast = friendlyError(raw, raw, get().language);
    set({ toast });
    window.setTimeout(() => {
      if (get().toast === toast) {
        set({ toast: null });
      }
    }, 3200);
  },
  setGoogleSyncStatus: (googleSyncStatus) => set({ googleSyncStatus }),
  completeWelcome: () => {
    try {
      localStorage.setItem("spotmel-welcome-done-v1", "1");
    } catch {
      // ignore
    }
    set({ welcomeDone: true });
  },
}));

export function useT() {
  const language = useSpotMelStore((s) => s.language);
  const t = useCallback(
    (key: I18nKey, vars?: Record<string, string | number>) => translate(language, key, vars),
    [language],
  );
  return { t, language };
}
