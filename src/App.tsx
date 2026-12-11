import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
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
import spotmelLogo from "./assets/spotmel-logo.png";
import { PixelArtBackdrop } from "./components/hardware/PixelArtBackdrop";
import { SceneDrawer } from "./components/hardware/SceneDrawer";
import { SkinDrawer } from "./components/hardware/SkinDrawer";
import { Modals } from "./components/Modals";
import { PlayerBar } from "./components/PlayerBar";
import { RightPanel } from "./components/RightPanel";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { UpdateModal } from "./components/UpdateModal";
import { MainView } from "./components/Views";
import { useSpotMelStore } from "./store/useSpotMelStore";
import type {
  BrowseSection,
  DownloadEntry,
  PlayerStateSnapshot,
  PlaylistDetail,
  PlaylistSummary,
  ThemeStyle,
  Track,
} from "./types";

const DRAWER_THEMES: { id: ThemeStyle; label: string }[] = [
  { id: "blue", label: "Azul" },
  { id: "pink", label: "Rosa" },
  { id: "emerald", label: "Esmeralda" },
  { id: "amber", label: "Ámbar" },
  { id: "violet", label: "Violeta" },
  { id: "silver", label: "Plata" },
  { id: "crimson", label: "Carmesí" },
  { id: "cyan", label: "Cian" },
  { id: "coral", label: "Coral" },
  { id: "lime", label: "Lima" },
  { id: "indigo", label: "Índigo" },
  { id: "rosegold", label: "Oro rosa" },
];

export default function App() {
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
    networkOffline,
    updateCheckedThisSession,
    checkForUpdates,
    showToast,
  } = useSpotMelStore();

  const currentView = history[historyIndex];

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
    if (!initialized || networkOffline || settings?.offlineMode || updateCheckedThisSession) return;
    void checkForUpdates(false);
  }, [initialized, networkOffline, settings?.offlineMode, updateCheckedThisSession, checkForUpdates]);

  useEffect(() => {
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

    void Promise.all([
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
          showToast(friendlyError(e.payload, "No se pudo descargar una canción. Reintenta con buena conexión."));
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
          showToast("Conectando cuenta de Spotify...");
          void api
            .completeSpotifyCookie(e.payload)
            .then(async (profile) => {
              useSpotMelStore.setState({ settings: await api.getSettings() });
              await Promise.all([
                useSpotMelStore.getState().refreshHome(),
                refreshLibrary(),
              ]);
              showToast(`Spotify conectado: ${profile.displayName}`);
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
              showToast(`Spotify conectado: ${profile.displayName}`);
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
    ]).then((fns) => {
      unlisteners.push(...fns);
    });
    return () => {
      if (flushTimer !== null) window.clearTimeout(flushTimer);
      for (const unlisten of unlisteners) unlisten();
    };
  }, [setPlayerState, setPositionMs, setDownloads, upsertDownloadEntries, refreshLibrary, showToast]);

  useEffect(() => {
    const handleOffline = () => {
      setNetworkOffline(true);
      showToast("Sin conexión · Modo offline automático activo");
    };
    const handleOnline = () => {
      setNetworkOffline(false);
      void refreshHome();
      void refreshLibrary();
      showToast("Conexión restaurada");
    };
    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);
    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [setNetworkOffline, refreshHome, refreshLibrary, showToast]);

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
    };
    window.addEventListener("pagehide", onHidden);
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("spotmel-resume", onVisible);
    return () => {
      window.removeEventListener("pagehide", onHidden);
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("spotmel-resume", onVisible);
    };
  }, [setPlayerState, refreshDownloads]);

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

  if (!initialized) {
    return (
      <div className="splash-screen">
        <img src={spotmelLogo} alt="SpotMel" className="splash-logo" />
        <div className="spinner-xs lg" />
        <p>Iniciando SpotMel...</p>
      </div>
    );
  }

  const userInitial = (settings?.spotifyUserName || "S").slice(0, 1).toUpperCase();

  return (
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
      <nav className="mobile-bottom-nav" aria-label="Navegación móvil">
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
          <span>Inicio</span>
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
          <span>Buscar</span>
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
          <span>Biblioteca</span>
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
          <span>{mobileCreateOpen ? "Cerrar" : "Crear"}</span>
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
            aria-label="Perfil y configuración rápida"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="drawer-user-header">
              <span className="mobile-avatar-btn lg">
                {settings?.spotifyUserImage ? (
                  <img
                    src={settings.spotifyUserImage}
                    alt={settings.spotifyUserName || "Perfil"}
                    className="mobile-avatar-img"
                  />
                ) : (
                  userInitial
                )}
              </span>
              <div>
                <strong>{settings?.spotifyUserName || "SpotMel"}</strong>
                <span>{settings?.offlineMode ? "Modo sin conexión" : "En línea"}</span>
              </div>
            </div>

            <div className="drawer-theme-box">
              <span>Estilo visual</span>
              <div className="drawer-theme-pills">
                {DRAWER_THEMES.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className="chip"
                    aria-selected={themeStyle === t.id}
                    onClick={() => void useSpotMelStore.getState().setThemeStyle(t.id)}
                  >
                    <span className="theme-dot" data-style={t.id} /> {t.label}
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
                <ListMusic size={20} /> Cola e historial
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setRightPanel("jam");
                }}
              >
                <Radio size={20} /> Jam
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setSkinDrawerOpen(true);
                }}
              >
                <Layers size={20} /> Reproductor y estilos
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  setSceneDrawerOpen(true);
                }}
              >
                <Sparkles size={20} /> Atmósfera
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  navigate({ page: "settings" });
                }}
              >
                <Settings size={20} /> Configuración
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
            aria-label="Acciones rápidas"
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
                <strong>Playlist</strong>
                <span>Crea una playlist con tus canciones favoritas</span>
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
                <strong>Jam</strong>
                <span>Escucha música sincronizada con otros dispositivos</span>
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
                <strong>Personalizar MP3</strong>
                <span>Elige entre 8 estilos clásicos, retro y modernos</span>
              </div>
            </button>
          </div>
        </div>
      )}

      <SceneDrawer />
      <SkinDrawer />
      <Modals />
      <UpdateModal />

      {toast && (
        <div className="toast-banner" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
}
