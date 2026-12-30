import { api, friendlyError, isExternalMusicUrl, trackKey, trackSignature } from "../api";
import { translate } from "../i18n";
import type { AppSettings, PlayerStateSnapshot, ThemeStyle, Track } from "../types";
import {
  DEFAULT_CUSTOM_GROUP_ID,
  loadCustomBackgroundData,
  type CustomBackgroundGroup,
  type CustomBackgroundItem,
} from "../utils/customBackgrounds";
import {
  applyThemeDom,
  parseTheme,
  readCachedPendingUpdate,
  withTimeout,
  type InitialStorePrefs,
} from "./persistence";
import type { SpotMelStore, StoreGet, StoreSet } from "./types";

type LibrarySliceKeys =
  | "initialized"
  | "diagnostics"
  | "settings"
  | "player"
  | "homeSections"
  | "homeLoading"
  | "playlists"
  | "likedTracks"
  | "likedKeys"
  | "likedSigs"
  | "downloads"
  | "syncedCollections"
  | "localTracks"
  | "recentSearches"
  | "searchQuery"
  | "searchResult"
  | "searchLoading"
  | "activePlaylist"
  | "activeAlbum"
  | "activeArtist"
  | "detailLoading"
  | "sourcePickerTrack"
  | "sourceCandidates"
  | "sourceLoading"
  | "createPlaylistModal"
  | "bootstrap"
  | "refreshHome"
  | "refreshLibrary"
  | "refreshDownloads"
  | "setPlayerState"
  | "setPositionMs"
  | "setDownloads"
  | "upsertDownloadEntries"
  | "switchProvider"
  | "runSearch"
  | "openExternalMusicUrl"
  | "toggleLike"
  | "openSourcePicker"
  | "closeSourcePicker"
  | "selectAudioSource"
  | "openCreatePlaylist"
  | "closeCreatePlaylist"
  | "submitCreatePlaylist";

let lastLocalLikeMutationAt = 0;

export function wasRecentLocalLikeMutation(windowMs = 1500): boolean {
  return Date.now() - lastLocalLikeMutationAt < windowMs;
}

function applyLikeDelta(
  prev: { likedTracks: Track[]; likedKeys: Set<string>; likedSigs: Set<string> },
  track: Track,
  likedNow: boolean,
) {
  const key = trackKey(track);
  const sig = trackSignature(track);
  let nextTracks = prev.likedTracks;
  let nextKeys = prev.likedKeys;
  let nextSigs = prev.likedSigs;
  if (likedNow) {
    if (!nextTracks.some((t) => trackKey(t) === key || (sig && trackSignature(t) === sig))) {
      nextTracks = [track, ...nextTracks];
      nextKeys = new Set(prev.likedKeys);
      nextKeys.add(key);
      if (sig) {
        nextSigs = new Set(prev.likedSigs);
        nextSigs.add(sig);
      }
    }
  } else {
    nextTracks = nextTracks.filter(
      (t) => trackKey(t) !== key && (!sig || trackSignature(t) !== sig),
    );
    nextKeys = new Set(nextTracks.map(trackKey));
    nextSigs = new Set(nextTracks.map(trackSignature).filter(Boolean));
  }
  return { likedTracks: nextTracks, likedKeys: nextKeys, likedSigs: nextSigs };
}

export function createLibrarySlice(
  set: StoreSet,
  get: StoreGet,
  prefs: InitialStorePrefs,
): Pick<SpotMelStore, LibrarySliceKeys> {
  return {
    initialized: false,
    diagnostics: null,
    settings: null,
    player: null,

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

    sourcePickerTrack: null,
    sourceCandidates: [],
    sourceLoading: false,

    createPlaylistModal: { open: false, seedTracks: [] },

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
        const syncedStyle: ThemeStyle = parseTheme(settings?.themeStyle ?? prefs.initialTheme);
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
          get().showToast(
            friendlyError(e, translate(get().language, "store.refreshHomeErr"), get().language),
          );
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
          friendlyError(
            e,
            translate(get().language, "store.searchOfflineFallback"),
            get().language,
          ),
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
      const prev = get();
      const key = trackKey(track);
      const sig = trackSignature(track);
      const wasLiked =
        prev.likedKeys.has(key) || (sig ? prev.likedSigs.has(sig) : false);
      const optimisticLiked = !wasLiked;
      lastLocalLikeMutationAt = Date.now();
      set((s) => applyLikeDelta(s, track, optimisticLiked));
      try {
        const likedNow = await api.toggleLikeTrack(track);
        lastLocalLikeMutationAt = Date.now();
        if (likedNow !== optimisticLiked) {
          set((s) => applyLikeDelta(s, track, likedNow));
        }
        const lang = get().language;
        get().showToast(
          likedNow
            ? get().settings?.autoDownloadLiked
              ? translate(lang, "store.likeAddedAuto")
              : translate(lang, "store.likeAdded")
            : translate(lang, "store.likeRemoved"),
        );
      } catch (e) {
        lastLocalLikeMutationAt = 0;
        set({
          likedTracks: prev.likedTracks,
          likedKeys: prev.likedKeys,
          likedSigs: prev.likedSigs,
        });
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
        get().showToast(
          translate(get().language, "store.sourcePinned", { title: candidate.title }),
        );
      } catch (e) {
        get().showToast(translate(get().language, "store.sourceError", { err: String(e) }));
      }
    },

    openCreatePlaylist: (seedTracks = []) =>
      set({ createPlaylistModal: { open: true, seedTracks } }),

    closeCreatePlaylist: () => set({ createPlaylistModal: { open: false, seedTracks: [] } }),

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
        get().showToast(
          translate(get().language, "store.playlistCreateErr", { err: String(e) }),
        );
      }
    },
  };
}
