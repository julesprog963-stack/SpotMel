import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  CloudOff,
  Download,
  FileMusic,
  Home,
  Library,
  ListMusic,
  Palette,
  Plus,
  Radio,
  Search,
  Settings,
  X,
} from "lucide-react";
import { api } from "./api";
import { Modals } from "./components/Modals";
import { PlayerBar } from "./components/PlayerBar";
import { RightPanel } from "./components/RightPanel";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { MainView } from "./components/Views";
import { useSpotMelStore } from "./store/useSpotMelStore";
import type { DownloadEntry, PlayerStateSnapshot } from "./types";

export default function App() {
  const {
    initialized,
    bootstrap,
    setPlayerState,
    setPositionMs,
    setDownloads,
    refreshLibrary,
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
    openCreatePlaylist,
    settings,
    themeStyle,
    toggleThemeStyle,
    showToast,
  } = useSpotMelStore();

  const currentView = history[historyIndex];

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    const unlisteners: (() => void)[] = [];
    void Promise.all([
      listen<PlayerStateSnapshot>("player-state", (e) => {
        setPlayerState(e.payload);
      }),
      listen<number>("player-position", (e) => {
        setPositionMs(e.payload);
      }),
      listen<DownloadEntry[]>("downloads-updated", (e) => {
        setDownloads(e.payload);
      }),
      listen("likes-updated", () => {
        void refreshLibrary();
      }),
      listen<string>("spotify-oauth-code", (e) => {
        if (e.payload) {
          void api
            .completeSpotifyCallback(e.payload)
            .then(async (profile) => {
              useSpotMelStore.setState({ settings: await api.getSettings() });
              await refreshLibrary();
              showToast(`Spotify conectado: ${profile.displayName}`);
            })
            .catch((err) => showToast(String(err)));
        }
      }),
    ]).then((fns) => {
      unlisteners.push(...fns);
    });
    return () => {
      for (const unlisten of unlisteners) unlisten();
    };
  }, [setPlayerState, setPositionMs, setDownloads, refreshLibrary, showToast]);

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
        <div className="spinner-xs lg" />
        <p>Iniciando SpotMel...</p>
      </div>
    );
  }

  const userInitial = (settings?.spotifyUserName || "S").slice(0, 1).toUpperCase();

  return (
    <div className="app-shell" data-right-open={Boolean(rightPanel)}>
      <TopBar />

      <div className="app-body">
        <Sidebar />

        <main className="main-content" id="spotmel-main">
          <MainView />
        </main>

        <RightPanel />
      </div>

      <PlayerBar />

      {/* Mobile Spotify-style 5-tab Bottom Navigation */}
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
          <Home size={21} />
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
          <Search size={21} />
          <span>Buscar</span>
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          data-active={!mobileCreateOpen && currentView?.page === "library"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "library" });
          }}
        >
          <Library size={21} />
          <span>Tu biblioteca</span>
        </button>

        <button
          type="button"
          className="mobile-nav-item"
          data-active={!mobileCreateOpen && currentView?.page === "downloads"}
          onClick={() => {
            setMobileCreateOpen(false);
            setRightPanel(null);
            navigate({ page: "downloads" });
          }}
        >
          <Download size={21} />
          <span>Descargas</span>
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
          {mobileCreateOpen ? (
            <span className="mobile-create-close">
              <X size={19} />
            </span>
          ) : (
            <Plus size={22} />
          )}
          <span>{mobileCreateOpen ? "Cerrar" : "Crear"}</span>
        </button>
      </nav>

      {/* Mobile Left Profile & Settings Drawer (matches Spotify #3) */}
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
              <span className="mobile-avatar-btn lg">{userInitial}</span>
              <div>
                <strong>{settings?.spotifyUserName || "SpotMel"}</strong>
                <span>{settings?.metadataProvider === "spotify" ? "Spotify + YTM" : "YouTube Music"}</span>
              </div>
            </div>

            <div className="drawer-theme-box">
              <span>Estilo visual</span>
              <div className="drawer-theme-pills">
                <button
                  type="button"
                  className="chip"
                  aria-selected={themeStyle === "blue"}
                  onClick={() => void useSpotMelStore.getState().setThemeStyle("blue")}
                >
                  <span className="theme-dot" data-style="blue" /> Azul
                </button>
                <button
                  type="button"
                  className="chip"
                  aria-selected={themeStyle === "pink"}
                  onClick={() => void useSpotMelStore.getState().setThemeStyle("pink")}
                >
                  <span className="theme-dot" data-style="pink" /> Rosa
                </button>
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
                <Radio size={20} /> Jam en red local
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  navigate({ page: "downloads" });
                }}
              >
                <Download size={20} /> Descargas offline
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  navigate({ page: "localFiles" });
                }}
              >
                <FileMusic size={20} /> Archivos locales
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (!settings) return;
                  const next = !settings.offlineMode;
                  const updated = await api.updateSettings({ offlineMode: next });
                  useSpotMelStore.setState({ settings: updated });
                  showToast(next ? "Modo offline activado" : "Modo en línea");
                }}
              >
                <CloudOff size={20} /> {settings?.offlineMode ? "Desactivar Offline" : "Activar Offline"}
              </button>
              <button
                type="button"
                onClick={() => {
                  setMobileDrawerOpen(false);
                  navigate({ page: "settings" });
                }}
              >
                <Settings size={20} /> Configuración y privacidad
              </button>
            </nav>
          </aside>
        </div>
      )}

      {/* Mobile "+ Crear" Action Sheet (matches Spotify #8) */}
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
                <strong>Jam en red local</strong>
                <span>Escucha música sincronizada con otros dispositivos</span>
              </div>
            </button>

            <button
              type="button"
              className="create-sheet-row"
              onClick={() => {
                setMobileCreateOpen(false);
                navigate({ page: "localFiles" });
              }}
            >
              <span className="create-sheet-icon">
                <FileMusic size={20} />
              </span>
              <div>
                <strong>Música local</strong>
                <span>Escanea y reproduce MP3, FLAC u OPUS de tu teléfono</span>
              </div>
            </button>

            <button
              type="button"
              className="create-sheet-row"
              onClick={() => {
                void toggleThemeStyle();
                setMobileCreateOpen(false);
              }}
            >
              <span className="create-sheet-icon">
                <Palette size={20} />
              </span>
              <div>
                <strong>Cambiar estilo a {themeStyle === "blue" ? "Rosa" : "Azul"}</strong>
                <span>Alterna entre la paleta Azul y Rosa al instante</span>
              </div>
            </button>
          </div>
        </div>
      )}

      <Modals />

      {toast && (
        <div className="toast-banner" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
}
