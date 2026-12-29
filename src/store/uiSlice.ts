import { api, friendlyError } from "../api";
import { translate } from "../i18n";
import type { InitialStorePrefs } from "./persistence";
import type { SpotMelStore, StoreGet, StoreSet } from "./types";

type UiSliceKeys =
  | "history"
  | "historyIndex"
  | "rightPanel"
  | "sidebarCompact"
  | "libraryFilter"
  | "librarySearch"
  | "libraryViewMode"
  | "mobileNowPlayingOpen"
  | "mobileDrawerOpen"
  | "mobileCreateOpen"
  | "sceneDrawerOpen"
  | "skinDrawerOpen"
  | "dragPayload"
  | "addToPlaylistTrack"
  | "shareTrack"
  | "updateInfo"
  | "updateModalOpen"
  | "checkingUpdate"
  | "lastUpdateCheckAt"
  | "lastUpdateCheckOk"
  | "toast"
  | "googleSyncStatus"
  | "welcomeDone"
  | "navigate"
  | "goBack"
  | "goForward"
  | "setRightPanel"
  | "toggleRightPanel"
  | "setSidebarCompact"
  | "setLibraryFilter"
  | "setLibrarySearch"
  | "setLibraryViewMode"
  | "setMobileNowPlayingOpen"
  | "setMobileDrawerOpen"
  | "setMobileCreateOpen"
  | "setSceneDrawerOpen"
  | "setSkinDrawerOpen"
  | "setAddToPlaylistTrack"
  | "setShareTrack"
  | "setDragPayload"
  | "checkForUpdates"
  | "maybeAutoCheckUpdates"
  | "openUpdateModal"
  | "closeUpdateModal"
  | "showToast"
  | "setGoogleSyncStatus"
  | "completeWelcome";

export function createUiSlice(
  set: StoreSet,
  get: StoreGet,
  prefs: InitialStorePrefs,
): Pick<SpotMelStore, UiSliceKeys> {
  return {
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

    dragPayload: null,
    addToPlaylistTrack: null,
    shareTrack: null,
    updateInfo: null,
    updateModalOpen: false,
    checkingUpdate: false,
    lastUpdateCheckAt: 0,
    lastUpdateCheckOk: false,
    toast: null,
    googleSyncStatus: null,
    welcomeDone: prefs.initialWelcomeDone,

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
            get().showToast(
              friendlyError(e, translate(get().language, "store.openPlaylistErr"), get().language),
            );
          });
      } else if (view.page === "album") {
        set({ detailLoading: true, activeAlbum: null });
        api
          .getAlbumDetail(view.provider, view.id)
          .then((activeAlbum) => set({ activeAlbum, detailLoading: false }))
          .catch((e) => {
            set({ detailLoading: false });
            get().showToast(
              friendlyError(e, translate(get().language, "store.openAlbumErr"), get().language),
            );
          });
      } else if (view.page === "artist") {
        set({ detailLoading: true, activeArtist: null });
        api
          .getArtistDetail(view.provider, view.id)
          .then((activeArtist) => set({ activeArtist, detailLoading: false }))
          .catch((e) => {
            set({ detailLoading: false });
            get().showToast(
              friendlyError(e, translate(get().language, "store.openArtistErr"), get().language),
            );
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
            get().showToast(
              translate(get().language, "upd.upToDate", { ver: info.currentVersion }),
            );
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
  };
}
