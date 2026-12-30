import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useShallow } from "zustand/react/shallow";
import {
  Layers,
  ListMusic,
  Radio,
  Settings,
  Sparkles,
} from "lucide-react";
import { api, friendlyError, trackKey, trackSignature } from "./api";
import { PixelArtBackdrop } from "./components/hardware/PixelArtBackdrop";
import {
  PixelCloseIcon,
  PixelHomeIcon,
  PixelLibraryIcon,
  PixelPlusIcon,
  PixelSearchIcon,
} from "./components/hardware/PixelNavIcons";
import { PlayerBar } from "./components/PlayerBar";
import { Sidebar } from "./components/Sidebar";
import { SplashScreen } from "./components/SplashScreen";
import { TopBar } from "./components/TopBar";
import { MainView } from "./components/Views";

const SceneDrawer = lazy(() =>
  import("./components/hardware/SceneDrawer").then((m) => ({ default: m.SceneDrawer })),
);
const SkinDrawer = lazy(() =>
  import("./components/hardware/SkinDrawer").then((m) => ({ default: m.SkinDrawer })),
);
const Modals = lazy(() => import("./components/Modals").then((m) => ({ default: m.Modals })));
const RightPanel = lazy(() =>
  import("./components/RightPanel").then((m) => ({ default: m.RightPanel })),
);
const UpdateModal = lazy(() =>
  import("./components/UpdateModal").then((m) => ({ default: m.UpdateModal })),
);
import { getDrawerThemes, translate } from "./i18n";
import { wasRecentLocalLikeMutation } from "./store/librarySlice";
import { useSpotMelStore, useT } from "./store/useSpotMelStore";
import type {
  AppSettings,
  BrowseSection,
  DownloadEntry,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  Track,
} from "./types";

declare global {
  interface Window {
    __spotmelHandleBack?: () => boolean;
  }
}

export default function App() {
  const { t, language } = useT();
  const drawerThemes = getDrawerThemes(language);
  const {
    initialized,
    bootstrap,
    setPlayerState,
    setPositionMs,
    setDownloads,
    upsertDownloadEntries,
    refreshDownloads,
    refreshLibrary,
    refreshHome,
    setNetworkOffline,
    toast,
    history,
    historyIndex,
    navigate,
    rightPanel,
    setRightPanel,
    mobileDrawerOpen,
    setMobileDrawerOpen,
    mobileCreateOpen,
    setMobileCreateOpen,
    sceneDrawerOpen,
    setSceneDrawerOpen,
    skinDrawerOpen,
    setSkinDrawerOpen,
    updateModalOpen,
    hasActiveModal,
    pixelScene,
    sceneTheme,
    sceneOpacity,
    openCreatePlaylist,
    settings,
    themeStyle,
    networkOffline,
    maybeAutoCheckUpdates,
    showToast,
  } = useSpotMelStore(
    useShallow((s) => ({
      initialized: s.initialized,
      bootstrap: s.bootstrap,
      setPlayerState: s.setPlayerState,
      setPositionMs: s.setPositionMs,
      setDownloads: s.setDownloads,
      upsertDownloadEntries: s.upsertDownloadEntries,
      refreshDownloads: s.refreshDownloads,
      refreshLibrary: s.refreshLibrary,
      refreshHome: s.refreshHome,
      setNetworkOffline: s.setNetworkOffline,
      toast: s.toast,
      history: s.history,
      historyIndex: s.historyIndex,
      navigate: s.navigate,
      rightPanel: s.rightPanel,
      setRightPanel: s.setRightPanel,
      mobileDrawerOpen: s.mobileDrawerOpen,
      setMobileDrawerOpen: s.setMobileDrawerOpen,
      mobileCreateOpen: s.mobileCreateOpen,
      setMobileCreateOpen: s.setMobileCreateOpen,
      sceneDrawerOpen: s.sceneDrawerOpen,
      setSceneDrawerOpen: s.setSceneDrawerOpen,
      skinDrawerOpen: s.skinDrawerOpen,
      setSkinDrawerOpen: s.setSkinDrawerOpen,
      updateModalOpen: s.updateModalOpen,
      hasActiveModal: Boolean(
        s.sourcePickerTrack ||
          s.createPlaylistModal.open ||
          s.addToPlaylistTrack ||
          s.shareTrack,
      ),
      pixelScene: s.pixelScene,
      sceneTheme: s.sceneTheme,
      sceneOpacity: s.sceneOpacity,
      openCreatePlaylist: s.openCreatePlaylist,
      settings: s.settings,
      themeStyle: s.themeStyle,
      networkOffline: s.networkOffline,
      maybeAutoCheckUpdates: s.maybeAutoCheckUpdates,
      showToast: s.showToast,
    })),
  );

  const currentView = history[historyIndex];
  const [splashDone, setSplashDone] = useState(false);
  const handleSplashFinish = useCallback(() => setSplashDone(true), []);

  useEffect(() => {
    window.__spotmelHandleBack = () => {
      const st = useSpotMelStore.getState();
      if (st.sourcePickerTrack) {
        st.closeSourcePicker();
        return true;
      }
      if (st.addToPlaylistTrack) {
        st.setAddToPlaylistTrack(null);
        return true;
      }
      if (st.createPlaylistModal.open) {
        st.closeCreatePlaylist();
        return true;
      }
      if (st.updateModalOpen) {
        st.closeUpdateModal();
        return true;
      }
      if (st.shareTrack) {
        st.setShareTrack(null);
        return true;
      }
      const openDialogs = Array.from(document.querySelectorAll("dialog[open]")) as HTMLDialogElement[];
      if (openDialogs.length > 0) {
        const topDlg = openDialogs[openDialogs.length - 1];
        topDlg.dispatchEvent(new Event("cancel", { cancelable: true }));
        if (topDlg.open) topDlg.close();
        return true;
      }
      if (st.skinDrawerOpen) {
        st.setSkinDrawerOpen(false);
        return true;
      }
      if (st.sceneDrawerOpen) {
        st.setSceneDrawerOpen(false);
        return true;
      }
      if (st.mobileDrawerOpen) {
        st.setMobileDrawerOpen(false);
        return true;
      }
      if (st.mobileCreateOpen) {
        st.setMobileCreateOpen(false);
        return true;
      }
      if (st.rightPanel !== null) {
        st.setRightPanel(null);
        return true;
      }
      if (st.mobileNowPlayingOpen) {
        st.setMobileNowPlayingOpen(false);
        return true;
      }
      if (st.historyIndex > 0) {
        st.goBack();
        return true;
      }
      if (st.history[st.historyIndex]?.page !== "home") {
        st.navigate({ page: "home" });
        return true;
      }
      return false;
    };
    return () => {
      delete window.__spotmelHandleBack;
    };
  }, []);

  useEffect(() => {
    if (typeof document !== "undefined" && typeof navigator !== "undefined") {
      const nav = navigator as Navigator & { deviceMemory?: number };
      const lowMem = typeof nav.deviceMemory === "number" && nav.deviceMemory <= 4;
      const lowCpu = typeof nav.hardwareConcurrency === "number" && nav.hardwareConcurrency <= 4;
      if (lowMem || lowCpu) {
        document.documentElement.dataset.lowSpec = "true";
      }
    }
    void bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    maybeAutoCheckUpdates();
  }, [initialized, networkOffline, settings?.offlineMode, maybeAutoCheckUpdates]);

  useEffect(() => {
    let cancelled = false;
    const unlisteners: (() => void)[] = [];
    const pendingItems = new Map<string, DownloadEntry>();
    let flushTimer: number | null = null;
    const flushItems = () => {
      flushTimer = null;
      if (pendingItems.size === 0) return;
      const batch = Array.from(pendingItems.values());
      pendingItems.clear();
      upsertDownloadEntries(batch);
    };

    const registrations = [
      listen<PlayerStateSnapshot>("player-state", (e) => {
        setPlayerState(e.payload);
        if (e.payload.status === "error" && e.payload.error) {
          showToast(e.payload.error);
        }
      }),
      listen<number>("player-position", (e) => {
        setPositionMs(e.payload);
      }),
      listen<DownloadEntry[]>("downloads-updated", (e) => {
        pendingItems.clear();
        if (flushTimer !== null) {
          window.clearTimeout(flushTimer);
          flushTimer = null;
        }
        setDownloads(e.payload);
      }),
      listen<DownloadEntry>("download-item-updated", (e) => {
        if (!e.payload) return;
        pendingItems.set(e.payload.trackKey, e.payload);
        if (flushTimer === null) {
          flushTimer = window.setTimeout(flushItems, 400);
        }
      }),
      listen<string>("download-error", (e) => {
        if (e.payload) {
          const lang = useSpotMelStore.getState().language;
          showToast(friendlyError(e.payload, translate(lang, "store.downloadErr"), lang));
        }
      }),
      listen("likes-updated", () => {
        if (wasRecentLocalLikeMutation()) return;
        void refreshLibrary();
      }),
      listen<AppSettings>("settings-updated", (e) => {
        if (e.payload) {
          useSpotMelStore.setState({ settings: e.payload });
        }
      }),
      listen<BrowseSection[]>("home-updated", (e) => {
        if (Array.isArray(e.payload) && e.payload.length > 0) {
          useSpotMelStore.setState({ homeSections: e.payload, homeLoading: false });
          void api.getSettings().then((s) => useSpotMelStore.setState({ settings: s })).catch(() => {});
        }
      }),
      listen<PlaylistSummary[]>("playlists-updated", (e) => {
        if (Array.isArray(e.payload)) {
          useSpotMelStore.setState({ playlists: e.payload });
        }
      }),
      listen<Track[]>("liked-tracks-updated", (e) => {
        if (Array.isArray(e.payload)) {
          useSpotMelStore.setState({
            likedTracks: e.payload,
            likedKeys: new Set(e.payload.map(trackKey)),
            likedSigs: new Set(e.payload.map(trackSignature).filter(Boolean)),
          });
        }
      }),
      listen<PlaylistDetail>("playlist-updated", (e) => {
        const cur = useSpotMelStore.getState().activePlaylist;
        if (cur && e.payload && cur.summary.id === e.payload.summary.id) {
          useSpotMelStore.setState({ activePlaylist: e.payload });
        }
      }),
      listen<Track[]>("local-tracks-updated", (e) => {
        if (Array.isArray(e.payload)) {
          useSpotMelStore.setState({ localTracks: e.payload });
        }
      }),
      listen<Track[]>("local-tracks-patched", (e) => {
        if (!Array.isArray(e.payload) || e.payload.length === 0) return;
        const patches = new Map<string, Track>();
        for (const t of e.payload) {
          patches.set(t.localPath ?? t.id, t);
        }
        useSpotMelStore.setState((state) => {
          let changed = false;
          const next = state.localTracks.map((t) => {
            const p = patches.get(t.localPath ?? t.id);
            if (!p) return t;
            patches.delete(t.localPath ?? t.id);
            changed = true;
            return p;
          });
          if (patches.size > 0) {
            changed = true;
            for (const p of patches.values()) next.push(p);
          }
          return changed ? { localTracks: next } : state;
        });
      }),
      listen("spotify-sp-dc-ready", () => {
        const lang = useSpotMelStore.getState().language;
        showToast(translate(lang, "app.spotifyConnecting"));
        void api
          .completeSpotifyCookie()
          .then(async (profile) => {
            useSpotMelStore.setState({
              settings: await api.getSettings(),
              homeLoading: true,
            });
            await Promise.all([
              useSpotMelStore.getState().refreshHome(),
              refreshLibrary(),
            ]);
            useSpotMelStore.setState({ settings: await api.getSettings() });
            showToast(
              translate(useSpotMelStore.getState().language, "app.spotifyConnected", {
                name: profile.displayName,
              }),
            );
          })
          .catch((err) => showToast(`Spotify: ${String(err)}`));
      }),
      listen("spotify-oauth-code-ready", () => {
        const lang = useSpotMelStore.getState().language;
        showToast(translate(lang, "app.spotifyConnecting"));
        void api
          .completeSpotifyCallback()
          .then(async (profile) => {
            useSpotMelStore.setState({
              settings: await api.getSettings(),
              homeLoading: true,
            });
            await Promise.all([
              useSpotMelStore.getState().refreshHome(),
              refreshLibrary(),
            ]);
            useSpotMelStore.setState({ settings: await api.getSettings() });
            showToast(
              translate(useSpotMelStore.getState().language, "app.spotifyConnected", {
                name: profile.displayName,
              }),
            );
          })
          .catch((err) => showToast(`Spotify: ${String(err)}`));
      }),
      listen<string>("spotify-oauth-error", (e) => {
        if (e.payload) {
          showToast(e.payload);
        }
      }),
      listen("ytmusic-cookie-ready", () => {
        showToast(translate(useSpotMelStore.getState().language, "set.ytmConnecting"));
        void api
          .completeYtMusicCookie()
          .then(async (profile) => {
            useSpotMelStore.setState({ settings: await api.getSettings() });
            await refreshLibrary();
            showToast(
              translate(useSpotMelStore.getState().language, "set.ytmConnectedToast", {
                name: profile.displayName,
              }),
            );
          })
          .catch((err) => showToast(`YouTube Music: ${String(err)}`));
      }),
      listen<string>("ytmusic-auth-error", (e) => {
        if (e.payload) {
          showToast(e.payload);
        }
      }),
      listen<number>("player-volume", (e) => {
        if (typeof e.payload === "number") {
          useSpotMelStore.setState((s) =>
            s.player ? { player: { ...s.player, volume: e.payload, muted: e.payload === 0 ? s.player.muted : false } } : s,
          );
        }
      }),
      listen<string>("spotify-sync-warning", (e) => {
        if (e.payload) {
          showToast(e.payload);
        }
      }),
      listen<string>("external-url", (e) => {
        if (e.payload) {
          window.dispatchEvent(new CustomEvent("spotmel-external-url", { detail: e.payload }));
        }
      }),
    ];
    for (const registration of registrations) {
      void registration.then((unlisten) => {
        if (cancelled) unlisten();
        else unlisteners.push(unlisten);
      }).catch((error) => console.error("Could not register a SpotMel event listener", error));
    }
    return () => {
      cancelled = true;
      if (flushTimer !== null) window.clearTimeout(flushTimer);
      for (const unlisten of unlisteners) unlisten();
    };
  }, [setPlayerState, setPositionMs, setDownloads, upsertDownloadEntries, refreshLibrary, showToast]);

  useEffect(() => {
    const handleOffline = () => {
      setNetworkOffline(true);
      showToast(translate(useSpotMelStore.getState().language, "app.offlineAutoToast"));
    };
    const handleOnline = () => {
      setNetworkOffline(false);
      void refreshHome();
      void refreshLibrary();
      maybeAutoCheckUpdates();
      showToast(translate(useSpotMelStore.getState().language, "app.onlineRestoredToast"));
    };
    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);
    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [setNetworkOffline, refreshHome, refreshLibrary, maybeAutoCheckUpdates, showToast]);

  useEffect(() => {
    const onHidden = () => {
      void api.savePlaybackPosition();
    };
    const onVisible = () => {
      if (document.visibilityState === "hidden") {
        onHidden();
        return;
      }
      document.documentElement.dataset.resumed = String(Date.now());
      void api.getPlayerState().then(setPlayerState).catch(() => {});
      void api
        .getSettings()
        .then((fresh) => {
          const prev = useSpotMelStore.getState().settings;
          useSpotMelStore.setState({ settings: fresh });
          if (
            prev &&
            (prev.spotifyLoggedIn !== fresh.spotifyLoggedIn ||
              prev.metadataProvider !== fresh.metadataProvider ||
              prev.localUserAvatar !== fresh.localUserAvatar ||
              prev.spotifyUserImage !== fresh.spotifyUserImage)
          ) {
            void useSpotMelStore.getState().refreshHome();
            void refreshLibrary();
          }
        })
        .catch(() => {});
      void refreshDownloads().catch(() => {});
      maybeAutoCheckUpdates();
    };
    window.addEventListener("pagehide", onHidden);
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("spotmel-resume", onVisible);
    return () => {
      window.removeEventListener("pagehide", onHidden);
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("spotmel-resume", onVisible);
    };
  }, [setPlayerState, refreshDownloads, maybeAutoCheckUpdates]);

  useEffect(() => {
    if (!initialized) return;
    let lastHandledUrl = "";
    let lastHandledAt = 0;

    const handleIncomingUrl = async (rawUrl: string) => {
      const url = rawUrl.trim();
      const now = Date.now();
      if (!url || (url === lastHandledUrl && now - lastHandledAt < 2500)) return;
      lastHandledUrl = url;
      lastHandledAt = now;
      await useSpotMelStore.getState().openExternalMusicUrl(url);
    };

    const flushPending = () => {
      void api.takePendingExternalUrl().then((pending) => {
        if (pending) void handleIncomingUrl(pending);
      }).catch(() => {});
    };

    flushPending();
    const onExtEvent = (ev: Event) => {
      const detail = (ev as CustomEvent<string>).detail;
      if (detail) void handleIncomingUrl(detail);
    };
    window.addEventListener("spotmel-external-url", onExtEvent);
    window.addEventListener("spotmel-resume", flushPending);
    return () => {
      window.removeEventListener("spotmel-external-url", onExtEvent);
      window.removeEventListener("spotmel-resume", flushPending);
    };
  }, [initialized, navigate, setPlayerState, showToast]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      if (tag === "input" || tag === "textarea" || tag === "select") return;
      if (e.code === "Space") {
        e.preventDefault();
        void api.togglePlayPause().then(setPlayerState);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setPlayerState]);

  const displayUserName = settings?.localUserName || settings?.spotifyUserName || "SpotMel";
  const displayAvatar = settings?.localUserAvatar || settings?.spotifyUserImage || null;
  const userInitial = displayUserName.slice(0, 1).toUpperCase();

  return (
    <>
      {!splashDone && (
        <SplashScreen
          key="spotmel-splash"
          initialized={initialized}
          startingLabel={t("app.starting")}
          onFinish={handleSplashFinish}
        />
      )}
      {initialized && (
        <div className="app-shell" data-right-open={Boolean(rightPanel)}>
      <PixelArtBackdrop
        scene={pixelScene}
        theme={sceneTheme}
        pageContext={currentView?.page}
        opacity={sceneOpacity}
        className="app-pixel-bg"
      />
      <TopBar />

      <div className="app-body">
        <Sidebar />

        <main className="main-content" id="spotmel-main">
          <MainView />
        </main>

        {rightPanel !== null && (
          <Suspense fallback={null}>
            <RightPanel />
          </Suspense>
        )}
      </div>

      <PlayerBar />

      {/* Mobile floating circular pixel-art navigation buttons */}
      <nav className="mobile-bottom-nav" aria-label={t("app.mobileNavAria")}>
        <button
          type="button"
          className="mobile-nav-item"
          aria-label={t("app.nav.home")}
          title={t("app.nav.home")}
          aria-current={!mobileCreateOpen && currentView?.page === "home" ? "page" : undefined}
          data-active={!mobileCreateOpen && currentView?.page === "home"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "home" });
          }}
        >
          <PixelHomeIcon active={!mobileCreateOpen && currentView?.page === "home"} />
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          aria-label={t("app.nav.search")}
          title={t("app.nav.search")}
          aria-current={!mobileCreateOpen && currentView?.page === "search" ? "page" : undefined}
          data-active={!mobileCreateOpen && currentView?.page === "search"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "search", query: useSpotMelStore.getState().searchQuery });
          }}
        >
          <PixelSearchIcon active={!mobileCreateOpen && currentView?.page === "search"} />
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          aria-label={t("app.nav.library")}
          title={t("app.nav.library")}
          aria-current={
            !mobileCreateOpen &&
            (currentView?.page === "library" || currentView?.page === "liked")
              ? "page"
              : undefined
          }
          data-active={
            !mobileCreateOpen &&
            (currentView?.page === "library" || currentView?.page === "liked")
          }
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "library" });
          }}
        >
          <PixelLibraryIcon
            active={
              !mobileCreateOpen &&
              (currentView?.page === "library" || currentView?.page === "liked")
            }
          />
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          aria-label={mobileCreateOpen ? t("app.nav.close") : t("app.nav.create")}
          title={mobileCreateOpen ? t("app.nav.close") : t("app.nav.create")}
          aria-expanded={mobileCreateOpen}
          data-active={mobileCreateOpen}
          onClick={() => {
            setRightPanel(null);
            setMobileCreateOpen(!mobileCreateOpen);
          }}
        >
          {mobileCreateOpen ? <PixelCloseIcon /> : <PixelPlusIcon />}
        </button>
      </nav>

      {/* Mobile Left Profile & Quick Settings Drawer */}
      {mobileDrawerOpen && (
        <div
          className="mobile-drawer-backdrop"
          role="presentation"
          onClick={() => setMobileDrawerOpen(false)}
        >
          <aside
            className="mobile-drawer"
            aria-label={t("app.drawer.aria")}
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="drawer-user-header drawer-user-trigger"
              onClick={() => {
                setMobileDrawerOpen(false);
                navigate({ page: "profile" });
              }}
            >
              <span className="mobile-avatar-btn lg">
                {displayAvatar ? (
                  <img
                    src={displayAvatar}
                    alt={displayUserName}
                    className="mobile-avatar-img"
                  />
                ) : (
                  userInitial
                )}
              </span>
              <div className="drawer-user-copy">
                <strong>{displayUserName}</strong>
                <span>{t("prof.openWallHint")}</span>
              </div>
            </button>

            <div className="drawer-theme-box">
              <span>{t("app.drawer.visualStyle")}</span>
              <div className="drawer-theme-pills">
                {drawerThemes.map((th) => (
                  <button
                    key={th.id}
                    type="button"
                    className="chip"
                    aria-selected={themeStyle === th.id}
                    onClick={() => void useSpotMelStore.getState().setThemeStyle(th.id)}
                  >
                    <span className="theme-dot" data-style={th.id} /> {th.label}
                  </button>
                ))}
              </div>
            </div>

            <nav className="drawer-menu">
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setRightPanel("queue");
                }}
              >
                <ListMusic size={20} /> {t("app.drawer.queueHistory")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setRightPanel("jam");
                }}
              >
                <Radio size={20} /> {t("app.drawer.jam")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setSkinDrawerOpen(true);
                }}
              >
                <Layers size={20} /> {t("app.drawer.playerStyles")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setSceneDrawerOpen(true);
                }}
              >
                <Sparkles size={20} /> {t("app.drawer.atmosphere")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  navigate({ page: "settings" });
                }}
              >
                <Settings size={20} /> {t("app.drawer.settings")}
              </button>
            </nav>
          </aside>
        </div>
      )}

      {/* Mobile "+ Crear" Action Sheet */}
      {mobileCreateOpen && (
        <div
          className="mobile-create-backdrop"
          role="presentation"
          onClick={() => setMobileCreateOpen(false)}
        >
          <div
            className="mobile-create-sheet"
            role="dialog"
            aria-label={t("app.createSheet.aria")}
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="create-sheet-row"
              onClick={() => {
                setMobileCreateOpen(false);
                openCreatePlaylist([]);
              }}
            >
              <span className="create-sheet-icon">
                <ListMusic size={20} />
              </span>
              <div>
                <strong>{t("app.createSheet.playlistTitle")}</strong>
                <span>{t("app.createSheet.playlistDesc")}</span>
              </div>
            </button>

            <button
              type="button"
              className="create-sheet-row"
              onClick={() => {
                setMobileCreateOpen(false);
                setRightPanel("jam");
              }}
            >
              <span className="create-sheet-icon accent">
                <Radio size={20} />
              </span>
              <div>
                <strong>{t("app.createSheet.jamTitle")}</strong>
                <span>{t("app.createSheet.jamDesc")}</span>
              </div>
            </button>

            <button
              type="button"
              className="create-sheet-row"
              onClick={() => {
                setMobileCreateOpen(false);
                setSkinDrawerOpen(true);
              }}
            >
              <span className="create-sheet-icon">
                <Layers size={20} />
              </span>
              <div>
                <strong>{t("app.createSheet.mp3Title")}</strong>
                <span>{t("app.createSheet.mp3Desc")}</span>
              </div>
            </button>
          </div>
        </div>
      )}

      <Suspense fallback={null}>
        {sceneDrawerOpen && <SceneDrawer />}
        {skinDrawerOpen && <SkinDrawer />}
        {hasActiveModal && <Modals />}
        {updateModalOpen && <UpdateModal suspended={!splashDone} />}
      </Suspense>

      {toast && (
        <div className="toast-banner" role="status" aria-live="polite">
          {toast}
        </div>
      )}
        </div>
      )}
    </>
  );
}
