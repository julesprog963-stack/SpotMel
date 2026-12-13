import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useShallow } from "zustand/react/shallow";
import {
  Home,
  Layers,
  Library,
  ListMusic,
  Plus,
  Radio,
  Search,
  Settings,
  Sparkles,
  X,
} from "lucide-react";
import { api, friendlyError, trackKey } from "./api";
import { PixelArtBackdrop } from "./components/hardware/PixelArtBackdrop";
import { SceneDrawer } from "./components/hardware/SceneDrawer";
import { SkinDrawer } from "./components/hardware/SkinDrawer";
import { Modals } from "./components/Modals";
import { PlayerBar } from "./components/PlayerBar";
import { RightPanel } from "./components/RightPanel";
import { Sidebar } from "./components/Sidebar";
import { SplashScreen } from "./components/SplashScreen";
import { TopBar } from "./components/TopBar";
import { UpdateModal } from "./components/UpdateModal";
import { MainView } from "./components/Views";
import { getDrawerThemes, translate } from "./i18n";
import { useSpotMelStore, useT } from "./store/useSpotMelStore";
import type {
  BrowseSection,
  DownloadEntry,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  Track,
} from "./types";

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
    setSceneDrawerOpen,
    setSkinDrawerOpen,
    pixelScene,
    sceneTheme,
    sceneOpacity,
    openCreatePlaylist,
    settings,
    themeStyle,
    languagePref,
    setLanguagePref,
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
      setSceneDrawerOpen: s.setSceneDrawerOpen,
      setSkinDrawerOpen: s.setSkinDrawerOpen,
      pixelScene: s.pixelScene,
      sceneTheme: s.sceneTheme,
      sceneOpacity: s.sceneOpacity,
      openCreatePlaylist: s.openCreatePlaylist,
      settings: s.settings,
      themeStyle: s.themeStyle,
      languagePref: s.languagePref,
      setLanguagePref: s.setLanguagePref,
      networkOffline: s.networkOffline,
      maybeAutoCheckUpdates: s.maybeAutoCheckUpdates,
      showToast: s.showToast,
    })),
  );

  const currentView = history[historyIndex];
  const [splashDone, setSplashDone] = useState(false);
  const handleSplashFinish = useCallback(() => setSplashDone(true), []);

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
        void refreshLibrary();
      }),
      listen<BrowseSection[]>("home-updated", (e) => {
        if (Array.isArray(e.payload) && e.payload.length > 0) {
          useSpotMelStore.setState({ homeSections: e.payload, homeLoading: false });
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
          });
        }
      }),
      listen<PlaylistDetail>("playlist-updated", (e) => {
        const cur = useSpotMelStore.getState().activePlaylist;
        if (cur && e.payload && cur.summary.id === e.payload.summary.id) {
          useSpotMelStore.setState({ activePlaylist: e.payload });
        }
      }),
      listen<string>("spotify-sp-dc", (e) => {
        if (e.payload) {
          const lang = useSpotMelStore.getState().language;
          showToast(translate(lang, "app.spotifyConnecting"));
          void api
            .completeSpotifyCookie(e.payload)
            .then(async (profile) => {
              useSpotMelStore.setState({ settings: await api.getSettings() });
              await Promise.all([
                useSpotMelStore.getState().refreshHome(),
                refreshLibrary(),
              ]);
              showToast(
                translate(useSpotMelStore.getState().language, "app.spotifyConnected", {
                  name: profile.displayName,
                }),
              );
            })
            .catch((err) => showToast(`Spotify: ${String(err)}`));
        }
      }),
      listen<string>("spotify-oauth-code", (e) => {
        if (e.payload) {
          void api
            .completeSpotifyCallback(e.payload)
            .then(async (profile) => {
              useSpotMelStore.setState({ settings: await api.getSettings() });
              await Promise.all([
                useSpotMelStore.getState().refreshHome(),
                refreshLibrary(),
              ]);
              showToast(
                translate(useSpotMelStore.getState().language, "app.spotifyConnected", {
                  name: profile.displayName,
                }),
              );
            })
            .catch((err) => showToast(`Spotify: ${String(err)}`));
        }
      }),
      listen<string>("spotify-oauth-error", (e) => {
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

  const userInitial = (settings?.spotifyUserName || "S").slice(0, 1).toUpperCase();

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

        <RightPanel />
      </div>

      <PlayerBar />

      {/* Mobile Material-3 style 4-tab Bottom Navigation */}
      <nav className="mobile-bottom-nav" aria-label={t("app.mobileNavAria")}>
        <button
          type="button"
          className="mobile-nav-item"
          data-active={!mobileCreateOpen && currentView?.page === "home"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "home" });
          }}
        >
          <span className="mobile-nav-pill">
            <Home size={20} strokeWidth={!mobileCreateOpen && currentView?.page === "home" ? 2.4 : 1.9} />
          </span>
          <span>{t("app.nav.home")}</span>
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          data-active={!mobileCreateOpen && currentView?.page === "search"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "search", query: useSpotMelStore.getState().searchQuery });
          }}
        >
          <span className="mobile-nav-pill">
            <Search size={20} strokeWidth={!mobileCreateOpen && currentView?.page === "search" ? 2.4 : 1.9} />
          </span>
          <span>{t("app.nav.search")}</span>
        </button>

        <button
          type="button"
          className="mobile-nav-item"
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
          <span className="mobile-nav-pill">
            <Library
              size={20}
              strokeWidth={
                !mobileCreateOpen && (currentView?.page === "library" || currentView?.page === "liked")
                  ? 2.4
                  : 1.9
              }
            />
          </span>
          <span>{t("app.nav.library")}</span>
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          data-active={mobileCreateOpen}
          onClick={() => {
            setRightPanel(null);
            setMobileCreateOpen(!mobileCreateOpen);
          }}
        >
          <span className="mobile-nav-pill">
            {mobileCreateOpen ? <X size={20} strokeWidth={2.4} /> : <Plus size={21} strokeWidth={2.1} />}
          </span>
          <span>{mobileCreateOpen ? t("app.nav.close") : t("app.nav.create")}</span>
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
            <div className="drawer-user-header">
              <span className="mobile-avatar-btn lg">
                {settings?.spotifyUserImage ? (
                  <img
                    src={settings.spotifyUserImage}
                    alt={settings.spotifyUserName || "SpotMel"}
                    className="mobile-avatar-img"
                  />
                ) : (
                  userInitial
                )}
              </span>
              <div>
                <strong>{settings?.spotifyUserName || "SpotMel"}</strong>
                <span>{settings?.offlineMode ? t("app.drawer.offlineMode") : t("app.drawer.online")}</span>
              </div>
            </div>

            <div className="drawer-theme-box">
              <span>{t("app.drawer.language")}</span>
              <div className="drawer-theme-pills">
                {(
                  [
                    ["auto", t("app.drawer.langAuto")],
                    ["es", "Español"],
                    ["en", "English"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    className="chip"
                    aria-selected={languagePref === id}
                    onClick={() => setLanguagePref(id)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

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

      <SceneDrawer />
      <SkinDrawer />
      <Modals />
      <UpdateModal suspended={!splashDone} />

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
