import { create } from "zustand";
import { api, trackKey } from "../api";
import type {
  AlbumDetail,
  AppSettings,
  ArtistDetail,
  AudioMatchCandidate,
  BrowseSection,
  DownloadEntry,
  EnvDiagnostics,
  MetadataProviderId,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  SearchResult,
  ThemeStyle,
  Track,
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
  toast: string | null;

  bootstrap: () => Promise<void>;
  refreshHome: () => Promise<void>;
  refreshLibrary: () => Promise<void>;
  refreshDownloads: () => Promise<void>;
  setPlayerState: (snap: PlayerStateSnapshot) => void;
  setPositionMs: (pos: number) => void;
  setDownloads: (entries: DownloadEntry[]) => void;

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

const initialTheme: ThemeStyle =
  typeof window !== "undefined" && localStorage.getItem("spotmel-theme") === "pink"
    ? "pink"
    : "blue";
applyThemeDom(initialTheme);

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
  toast: null,

  bootstrap: async () => {
    try {
      const [diagnostics, settings, player, downloads, syncedCollections, localTracks, recentSearches] =
        await Promise.all([
          api.checkEnvironment(),
          api.getSettings(),
          api.getPlayerState(),
          api.listDownloads(),
          api.listSyncedCollections(),
          api.listLocalFiles(),
          api.listRecentSearches(),
        ]);
      const syncedStyle: ThemeStyle = settings.themeStyle === "pink" ? "pink" : "blue";
      applyThemeDom(syncedStyle);
      set({
        initialized: true,
        diagnostics,
        settings,
        player,
        downloads,
        syncedCollections,
        localTracks,
        recentSearches,
        themeStyle: syncedStyle,
      });
      await Promise.all([get().refreshHome(), get().refreshLibrary()]);
    } catch (e) {
      get().showToast(`Error inicializando SpotMel: ${String(e)}`);
      set({ initialized: true });
    }
  },

  refreshHome: async () => {
    const settings = get().settings;
    if (!settings) return;
    if (typeof navigator !== "undefined" && !navigator.onLine) {
      set({ networkOffline: true, homeLoading: false });
      return;
    }
    set({ homeLoading: true });
    try {
      const sections = await api.getHomeFeed(settings.metadataProvider);
      set({ homeSections: sections, homeLoading: false, networkOffline: false });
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
        get().showToast(`Inicio: ${String(e)}`);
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

  setPlayerState: (player) => set({ player }),
  setPositionMs: (positionMs) =>
    set((s) => (s.player ? { player: { ...s.player, positionMs } } : s)),
  setDownloads: (downloads) => set({ downloads }),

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
          get().showToast(`Error abriendo playlist: ${String(e)}`);
        });
    } else if (view.page === "album") {
      set({ detailLoading: true, activeAlbum: null });
      api
        .getAlbumDetail(view.provider, view.id)
        .then((activeAlbum) => set({ activeAlbum, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(`Error abriendo álbum: ${String(e)}`);
        });
    } else if (view.page === "artist") {
      set({ detailLoading: true, activeArtist: null });
      api
        .getArtistDetail(view.provider, view.id)
        .then((activeArtist) => set({ activeArtist, detailLoading: false }))
        .catch((e) => {
          set({ detailLoading: false });
          get().showToast(`Error abriendo artista: ${String(e)}`);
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
      get().showToast(`Error buscando: ${String(e)}`);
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
  showToast: (toast) => {
    set({ toast });
    window.setTimeout(() => {
      if (get().toast === toast) {
        set({ toast: null });
      }
    }, 3400);
  },
}));
