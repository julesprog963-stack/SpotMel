import { useState, type FormEvent } from "react";
import {
  ChevronLeft,
  ChevronRight,
  CloudOff,
  Disc3,
  Home,
  Palette,
  Radio,
  Search,
  Settings,
  X,
} from "lucide-react";
import { api } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type { MetadataProviderId } from "../types";

export function TopBar() {
  const {
    history,
    historyIndex,
    goBack,
    goForward,
    navigate,
    settings,
    switchProvider,
    searchQuery,
    runSearch,
    recentSearches,
    player,
    toggleRightPanel,
    themeStyle,
    toggleThemeStyle,
    showToast,
  } = useSpotMelStore();

  const [localQuery, setLocalQuery] = useState(searchQuery);
  const [searchFocused, setSearchFocused] = useState(false);

  const currentView = history[historyIndex];
  const provider = settings?.metadataProvider ?? "ytmusic";

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    setSearchFocused(false);
    void runSearch(localQuery);
  };

  const toggleOffline = async () => {
    if (!settings) return;
    const next = !settings.offlineMode;
    const updated = await api.updateSettings({ offlineMode: next });
    useSpotMelStore.setState({ settings: updated });
    showToast(
      next
        ? "Modo sin conexión activado (solo descargas y archivos locales)"
        : "Modo en línea restaurado",
    );
    if (next) {
      navigate({ page: "downloads" });
    } else {
      void useSpotMelStore.getState().refreshHome();
    }
  };

  const handleProviderChange = (target: MetadataProviderId) => {
    if (target === provider) return;
    if (target === "spotify" && !settings?.spotifyLoggedIn) {
      showToast("Conecta tu cuenta de Spotify con tu Client ID en Ajustes");
      navigate({ page: "settings" });
      return;
    }
    void switchProvider(target);
  };

  return (
    <header className="top-bar">
      <div className="top-bar-nav">
        <div className="brand-inline">
          <span className="brand-badge" aria-hidden="true">
            <Disc3 size={18} />
          </span>
          <span className="brand-wordmark">SpotMel</span>
        </div>

        <button
          type="button"
          className="icon-btn"
          aria-label="Atrás"
          disabled={historyIndex <= 0}
          onClick={goBack}
        >
          <ChevronLeft size={18} />
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label="Adelante"
          disabled={historyIndex >= history.length - 1}
          onClick={goForward}
        >
          <ChevronRight size={18} />
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label="Inicio"
          aria-pressed={currentView?.page === "home"}
          onClick={() => navigate({ page: "home" })}
        >
          <Home size={18} />
        </button>
      </div>

      <div className="search-wrap">
        <form className="search-box" onSubmit={onSubmit} role="search">
          <Search size={16} className="search-icon" aria-hidden="true" />
          <input
            type="search"
            value={localQuery}
            onChange={(e) => setLocalQuery(e.target.value)}
            onFocus={() => setSearchFocused(true)}
            onBlur={() => setTimeout(() => setSearchFocused(false), 180)}
            placeholder="¿Qué quieres escuchar?"
            aria-label="Buscar canciones, álbumes, artistas o playlists"
          />
          {localQuery && (
            <button
              type="button"
              className="icon-btn-sm"
              aria-label="Limpiar búsqueda"
              onClick={() => setLocalQuery("")}
            >
              <X size={14} />
            </button>
          )}
        </form>

        {searchFocused && recentSearches.length > 0 && (
          <div className="recent-dropdown" role="listbox" aria-label="Búsquedas recientes">
            <div className="recent-dropdown-header">
              <span>Búsquedas recientes</span>
              <button
                type="button"
                className="link-btn"
                onMouseDown={() => {
                  void api.clearRecentSearches();
                  useSpotMelStore.setState({ recentSearches: [] });
                }}
              >
                Borrar
              </button>
            </div>
            {recentSearches.map((q) => (
              <button
                key={q}
                type="button"
                className="recent-item"
                onMouseDown={() => {
                  setLocalQuery(q);
                  void runSearch(q);
                }}
              >
                <Search size={14} />
                <span>{q}</span>
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="top-bar-actions">
        <button
          type="button"
          className="pill-btn theme-toggle-btn"
          onClick={() => void toggleThemeStyle()}
          title="Intercambiar tema visual (Azul / Rosa)"
        >
          <span className="theme-dot" data-style={themeStyle} aria-hidden="true" />
          <Palette size={14} />
          <span>{themeStyle === "blue" ? "Azul" : "Rosa"}</span>
        </button>

        <div className="provider-switcher" role="group" aria-label="Fuente de metadata">
          <button
            type="button"
            className="provider-pill"
            data-active={provider === "ytmusic"}
            onClick={() => handleProviderChange("ytmusic")}
            title="Usar YouTube Music para catálogo y búsqueda"
          >
            YT Music
          </button>
          <button
            type="button"
            className="provider-pill"
            data-active={provider === "spotify"}
            onClick={() => handleProviderChange("spotify")}
            title="Usar Spotify Web API para playlists y catálogo"
          >
            Spotify
          </button>
        </div>

        <button
          type="button"
          className="pill-btn"
          data-active={Boolean(settings?.offlineMode)}
          onClick={toggleOffline}
          title="Alternar modo sin conexión"
        >
          <CloudOff size={15} />
          <span>{settings?.offlineMode ? "Offline" : "En línea"}</span>
        </button>

        <button
          type="button"
          className="pill-btn"
          data-active={Boolean(player?.jam.active)}
          onClick={() => toggleRightPanel("jam")}
          title="Jam — escuchar en grupo"
        >
          <Radio size={15} />
          <span>{player?.jam.active ? `Jam · ${player.jam.roomCode}` : "Jam"}</span>
        </button>

        <button
          type="button"
          className="icon-btn"
          aria-label="Ajustes"
          aria-pressed={currentView?.page === "settings"}
          onClick={() => navigate({ page: "settings" })}
        >
          <Settings size={18} />
        </button>
      </div>
    </header>
  );
}
