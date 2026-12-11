import { create } from "zustand";
import { api, friendlyError, trackKey } from "../api";
import type {
  AlbumDetail,
  AppSettings,
  ArtistDetail,
  AudioMatchCandidate,
  BrowseSection,
  DownloadEntry,
  EnvDiagnostics,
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
  | { page: "localFiles" }
  | { page: "settings" };

export type RightPanelTab = "queue" | "nowPlaying" | "jam" | null;
export type LibraryFilter = "all" | "playlists" | "offline" | "local";
export type PixelSceneThemeId = "nocturno" | "antros" | "playero" | "folkloriko";
export type PixelSceneId =
  | "auto"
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
  playerMode: PlayerMode;
  mp3Skin: Mp3SkinId;
  themeStyle: ThemeStyle;
  networkOffline: boolean;

  homeSections: BrowseSection[];
  homeLoading: boolean;
  playlists: PlaylistSummary[];
  likedTracks: Track[];
  likedKeys: Set<string>;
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
  updateInfo: UpdateInfo | null;
  updateModalOpen: boolean;
  checkingUpdate: boolean;
  lastUpdateCheckAt: number;
  lastUpdateCheckOk: boolean;
  toast: string | null;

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
  setPlayerMode: (mode: PlayerMode) => void;
  setMp3Skin: (skin: Mp3SkinId) => void;
  setThemeStyle: (style: ThemeStyle) => Promise<void>;
  toggleThemeStyle: () => Promise<void>;
  setNetworkOffline: (offline: boolean) => void;

  switchProvider: (provider: MetadataProviderId) => Promise<void>;
  runSearch: (query: string) => Promise<void>;
  toggleLike: (track: Track) => Promise<void>;
  openSourcePicker: (track: Track) => Promise<void>;
  closeSourcePicker: () => void;
  selectAudioSource: (candidate: AudioMatchCandidate) => Promise<void>;

  openCreatePlaylist: (seedTracks?: Track[]) => void;
  closeCreatePlaylist: () => void;
  submitCreatePlaylist: (name: string, useSpotify: boolean) => Promise<void>;
  setAddToPlaylistTrack: (track: Track | null) => void;
  setDragPayload: (payload: DragPayload | null) => void;
  checkForUpdates: (manual?: boolean) => Promise<void>;
  maybeAutoCheckUpdates: () => void;
  closeUpdateModal: (skipThisVersion?: boolean) => void;
  showToast: (msg: string) => void;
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

const APP_VERSION = "1.0.8";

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
];

const savedScene = typeof window !== "undefined" ? localStorage.getItem("spotmel-pixel-scene") : null;
const initialScene: PixelSceneId = VALID_SCENE_IDS.includes(savedScene as PixelSceneId)
  ? (savedScene as PixelSceneId)
  : "auto";

const savedSceneTheme = typeof window !== "undefined" ? localStorage.getItem("spotmel-scene-theme") : null;
const initialSceneTheme: PixelSceneThemeId = VALID_SCENE_THEMES.includes(savedSceneTheme as PixelSceneThemeId)
  ? (savedSceneTheme as PixelSceneThemeId)
  : "nocturno";

const savedPlayerMode = typeof window !== "undefined" ? localStorage.getItem("spotmel-player-mode") : null;
const initialPlayerMode: PlayerMode = savedPlayerMode === "spotify" ? "spotify" : "mp3";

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
  playerMode: initialPlayerMode,
  mp3Skin: initialSkin,
  themeStyle: initialTheme,
  networkOffline: typeof navigator !== "undefined" ? !navigator.onLine : false,

  homeSections: [],
  homeLoading: false,
  playlists: [],
  likedTracks: [],
  likedKeys: new Set(),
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
  updateInfo: null,
  updateModalOpen: false,
  checkingUpdate: false,
  lastUpdateCheckAt: 0,
  lastUpdateCheckOk: false,
  toast: null,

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

      const [settings, player] = await Promise.all([settingsPromise, playerPromise]);
      const syncedStyle: ThemeStyle = parseTheme(settings?.themeStyle ?? initialTheme);
      applyThemeDom(syncedStyle);
      const cachedUpdate = settings && !settings.offlineMode ? readCachedPendingUpdate() : null;

      set({
        initialized: true,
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
      ]);
    } catch (e) {
      get().showToast(`Error inicializando SpotMel: ${String(e)}`);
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
        get().showToast(friendlyError(e, "No se pudo actualizar el inicio."));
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
      set({ playlists, likedTracks, likedKeys });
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
          get().showToast(friendlyError(e, "No se pudo abrir esta playlist."));
        });
    } else if (view.page === "album") {
      set({ detailLoading: true, activeAlbum: null });
      api
        .getAlbumDetail(view.provider, view.id)
        .then((activeAlbum) => set({ activeAlbum, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(friendlyError(e, "No se pudo abrir este álbum."));
        });
    } else if (view.page === "artist") {
      set({ detailLoading: true, activeArtist: null });
      api
        .getArtistDetail(view.provider, view.id)
        .then((activeArtist) => set({ activeArtist, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(friendlyError(e, "No se pudo abrir este artista."));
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
  },
  setThemeStyle: async (themeStyle) => {
    applyThemeDom(themeStyle);
    set({ themeStyle });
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
    get().showToast(next === "blue" ? "Estilo Azul activado" : "Estilo Rosa activado");
  },
  setNetworkOffline: (networkOffline) => set({ networkOffline }),

  switchProvider: async (metadataProvider) => {
    const settings = await api.updateSettings({ metadataProvider });
    set({ settings });
    get().showToast(
      `Metadata cambiada a ${metadataProvider === "spotify" ? "Spotify" : "YouTube Music"}`,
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
    const provider = get().settings?.metadataProvider ?? "ytmusic";
    get().navigate({ page: "search", query: q });
    set({ searchLoading: true });
    try {
      const searchResult = await api.searchMusic(provider, q);
      const recentSearches = await api.listRecentSearches();
      set({ searchResult, recentSearches, searchLoading: false });
    } catch (e) {
      set({ searchLoading: false });
      get().showToast(friendlyError(e, "Sin conexión. Conéctate a internet para buscar."));
    }
  },

  toggleLike: async (track) => {
    try {
      const likedNow = await api.toggleLikeTrack(track);
      const key = trackKey(track);
      set((s) => {
        const nextSet = new Set(s.likedKeys);
        let nextTracks = s.likedTracks;
        if (likedNow) {
          nextSet.add(key);
          if (!nextTracks.some((t) => trackKey(t) === key)) {
            nextTracks = [track, ...nextTracks];
          }
        } else {
          nextSet.delete(key);
          nextTracks = nextTracks.filter((t) => trackKey(t) !== key);
        }
        return { likedKeys: nextSet, likedTracks: nextTracks };
      });
      get().showToast(
        likedNow
          ? get().settings?.autoDownloadLiked
            ? "Añadida a Me gusta (descarga automática en cola)"
            : "Añadida a Tus me gusta"
          : "Quitada de Tus me gusta",
      );
    } catch (e) {
      get().showToast(`Error con Me gusta: ${String(e)}`);
    }
  },

  openSourcePicker: async (track) => {
    set({ sourcePickerTrack: track, sourceCandidates: [], sourceLoading: true });
    try {
      const sourceCandidates = await api.searchAudioAlternatives(track);
      set({ sourceCandidates, sourceLoading: false });
    } catch (e) {
      set({ sourceLoading: false });
      get().showToast(`No se pudieron buscar alternativas: ${String(e)}`);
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
      get().showToast(`Fuente fijada: ${candidate.title}`);
    } catch (e) {
      get().showToast(`Error cargando fuente: ${String(e)}`);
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
      const detail = await api.createPlaylist(
        name.trim() || "Mi playlist SpotMel",
        seeds,
        useSpotify,
      );
      await get().refreshLibrary();
      get().navigate({
        page: "playlist",
        provider: detail.summary.provider,
        id: detail.summary.id,
      });
      get().showToast(`Playlist "${detail.summary.name}" creada`);
    } catch (e) {
      get().showToast(`Error creando playlist: ${String(e)}`);
    }
  },

  setAddToPlaylistTrack: (addToPlaylistTrack) => set({ addToPlaylistTrack }),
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
          get().showToast(`Ya tienes la última versión (v${info.currentVersion})`);
        }
      }
    } catch (e) {
      set({
        checkingUpdate: false,
        lastUpdateCheckAt: Date.now(),
        lastUpdateCheckOk: false,
      });
      if (manual) {
        get().showToast(`No se pudo comprobar actualizaciones: ${String(e)}`);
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
    const toast = friendlyError(raw, raw);
    set({ toast });
    window.setTimeout(() => {
      if (get().toast === toast) {
        set({ toast: null });
      }
    }, 3200);
  },
}));
