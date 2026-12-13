import { useState, type FormEvent } from "react";
import {
  ChevronLeft,
  ChevronRight,
  CloudOff,
  Disc3,
  Home,
  Radio,
  Search,
  Settings,
  X,
} from "lucide-react";
import { api } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { MetadataProviderId } from "../types";

export function TopBar() {
  const { t } = useT();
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
      next ? t("top.offlineEnabledToast") : t("top.onlineEnabledToast"),
    );
    if (next) {
      navigate({ page: "liked" });
    } else {
      void useSpotMelStore.getState().refreshHome();
    }
  };

  const handleProviderChange = (target: MetadataProviderId) => {
    if (target === provider) return;
    if (target === "spotify" && !settings?.spotifyLoggedIn) {
      showToast(t("top.spotifyConnectNeeded"));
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
          aria-label={t("top.back")}
          disabled={historyIndex <= 0}
          onClick={goBack}
        >
          <ChevronLeft size={18} />
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label={t("top.forward")}
          disabled={historyIndex >= history.length - 1}
          onClick={goForward}
        >
          <ChevronRight size={18} />
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label={t("top.home")}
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
            placeholder={t("top.searchPlaceholder")}
            aria-label={t("top.searchAria")}
          />
          {localQuery && (
            <button
              type="button"
              className="icon-btn-sm"
              aria-label={t("top.clearSearch")}
              onClick={() => setLocalQuery("")}
            >
              <X size={14} />
            </button>
          )}
        </form>

        {searchFocused && recentSearches.length > 0 && (
          <div className="recent-dropdown" role="listbox" aria-label={t("top.recentSearches")}>
            <div className="recent-dropdown-header">
              <span>{t("top.recentSearches")}</span>
              <button
                type="button"
                className="link-btn"
                onMouseDown={() => {
                  void api.clearRecentSearches();
                  useSpotMelStore.setState({ recentSearches: [] });
                }}
              >
                {t("top.clear")}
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
        <div className="provider-switcher" role="group" aria-label={t("top.providerAria")}>
          <button
            type="button"
            className="provider-pill"
            data-active={provider === "ytmusic"}
            onClick={() => handleProviderChange("ytmusic")}
            title={t("top.ytmHint")}
          >
            YT Music
          </button>
          <button
            type="button"
            className="provider-pill"
            data-active={provider === "spotify"}
            onClick={() => handleProviderChange("spotify")}
            title={t("top.spotifyHint")}
          >
            Spotify
          </button>
        </div>

        <button
          type="button"
          className="pill-btn"
          data-active={Boolean(settings?.offlineMode)}
          onClick={toggleOffline}
          title={t("top.offlineToggleTitle")}
        >
          <CloudOff size={15} />
          <span>{settings?.offlineMode ? t("top.offline") : t("top.online")}</span>
        </button>

        <button
          type="button"
          className="pill-btn"
          data-active={Boolean(player?.jam.active)}
          onClick={() => toggleRightPanel("jam")}
          title={t("top.jamTitle")}
        >
          <Radio size={15} />
          <span>{player?.jam.active ? `Jam · ${player.jam.roomCode}` : "Jam"}</span>
        </button>

        <button
          type="button"
          className="icon-btn"
          aria-label={t("top.settings")}
          aria-pressed={currentView?.page === "settings"}
          onClick={() => navigate({ page: "settings" })}
        >
          <Settings size={18} />
        </button>

        <button
          type="button"
          className="topbar-avatar-btn"
          aria-label={t("prof.openWall")}
          aria-pressed={currentView?.page === "profile"}
          title={t("prof.openWall")}
          onClick={() => navigate({ page: "profile" })}
        >
          {settings?.localUserAvatar || settings?.spotifyUserImage ? (
            <img
              src={(settings?.localUserAvatar || settings?.spotifyUserImage)!}
              alt={settings?.localUserName || settings?.spotifyUserName || "SpotMel"}
              className="mobile-avatar-img"
            />
          ) : (
            (settings?.localUserName || settings?.spotifyUserName || "S")
              .slice(0, 1)
              .toUpperCase()
          )}
        </button>
      </div>
    </header>
  );
}
