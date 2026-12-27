import { CoverImage } from "./CoverImage";
import { useEffect, useRef, useState, type DragEvent, type FormEvent } from "react";
import {
  ArrowDown,
  CheckCircle2,
  ChevronLeft,
  CloudOff,
  Disc3,
  FolderOpen,
  HardDrive,
  Heart,
  Languages,
  LayoutGrid,
  List,
  ListMusic,
  Mic2,
  Pin,
  Play,
  Plus,
  RefreshCw,
  Search,
  Shuffle,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api, stripAccentsLower, trackKey } from "../api";
import { getBrowseCategories, getTimeGreeting } from "../i18n";
import { useSpotMelStore, useT, type LibraryFilter } from "../store/useSpotMelStore";
import type { AlbumSummary, LyricsTranslation, PlaylistSummary, Track } from "../types";
import { groupLocalTracksByFolder } from "../utils/localFolders";
import { SpotMelSignature } from "./SplashScreen";
import { PIXEL_SCENE_ASSETS } from "./hardware/PixelArtBackdrop";
import { LocalFoldersModal } from "./LocalFoldersModal";
import { TrackList } from "./TrackList";
import { ProfileView } from "./ProfileView";
import { SettingsView } from "./SettingsView";

function SpotMelLoader({ label }: { label: string }) {
  return (
    <div className="spotmel-loader" role="status" aria-live="polite">
      <div className="spotmel-loader-ring">
        <SpotMelSignature className="spotmel-loader-signature" />
      </div>
      <p className="spotmel-loader-text">{label}</p>
    </div>
  );
}

function DownloadRingButton({
  isSynced,
  isDownloading,
  progress,
  allDone,
  title,
  onClick,
}: {
  isSynced: boolean;
  isDownloading: boolean;
  progress: number;
  allDone: boolean;
  title: string;
  onClick: () => void;
}) {
  const r = 17;
  const circ = 2 * Math.PI * r;
  const clamped = Math.max(0.04, Math.min(1, progress));
  const dashOffset = circ * (1 - clamped);

  return (
    <button
      type="button"
      className="download-circle-btn"
      data-active={allDone || (isSynced && !isDownloading)}
      data-downloading={isDownloading}
      aria-pressed={isSynced}
      title={title}
      onClick={onClick}
    >
      {isDownloading && (
        <svg className="dl-ring-svg" viewBox="0 0 40 40" aria-hidden="true">
          <circle className="dl-ring-track" cx="20" cy="20" r={r} />
          <circle
            className="dl-ring-arc"
            cx="20"
            cy="20"
            r={r}
            strokeDasharray={circ}
            strokeDashoffset={dashOffset}
          />
        </svg>
      )}
      {allDone ? (
        <CheckCircle2 size={21} />
      ) : (
        <ArrowDown size={19} className={isDownloading ? "dl-arrow-pulse" : ""} />
      )}
    </button>
  );
}

function MobileAvatarButton() {
  const { t } = useT();
  const { settings, setMobileDrawerOpen } = useSpotMelStore();
  const displayName = settings?.localUserName || settings?.spotifyUserName || "SpotMel";
  const initial = displayName.slice(0, 1).toUpperCase();
  const avatarUrl = settings?.localUserAvatar || settings?.spotifyUserImage || null;
  return (
    <button
      type="button"
      className="mobile-avatar-btn"
      aria-label={t("app.drawer.aria")}
      onClick={() => setMobileDrawerOpen(true)}
    >
      {avatarUrl ? (
        <img src={avatarUrl} alt={displayName} className="mobile-avatar-img" />
      ) : (
        initial
      )}
    </button>
  );
}

export function MainView() {
  const { t, language } = useT();
  const browseCategories = getBrowseCategories(language);
  const {
    history,
    historyIndex,
    goBack,
    homeSections,
    homeLoading,
    refreshHome,
    searchQuery,
    runSearch,
    recentSearches,
    searchResult,
    searchLoading,
    playlists,
    likedTracks,
    downloads,
    syncedCollections,
    localTracks,
    activePlaylist,
    activeAlbum,
    activeArtist,
    detailLoading,
    settings,
    player,
    navigate,
    setPlayerState,
    refreshDownloads,
    refreshLibrary,
    setDragPayload,
    libraryFilter,
    setLibraryFilter,
    librarySearch,
    setLibrarySearch,
    libraryViewMode,
    setLibraryViewMode,
    openCreatePlaylist,
    setSceneDrawerOpen,
    networkOffline,
    switchProvider,
    showToast,
  } = useSpotMelStore();

  const view = history[historyIndex] ?? { page: "home" };
  const [homeChip, setHomeChip] = useState<"all" | "music" | "playlists">("all");
  const [searchTab, setSearchTab] = useState<"all" | "tracks" | "albums" | "artists" | "playlists">("all");
  const [searchInput, setSearchInput] = useState(searchQuery);
  const [filterText, setFilterText] = useState("");
  const [libSearchOpen, setLibSearchOpen] = useState(false);
  const [localFoldersOpen, setLocalFoldersOpen] = useState(false);
  const [lyrics, setLyrics] = useState<{ synced: boolean; lines: { timeMs: number | null; text: string }[]; plain: string | null } | null>(null);
  const [lyricsLoading, setLyricsLoading] = useState(false);
  const [lyricsRetryTick, setLyricsRetryTick] = useState(0);
  const [translateLyricsEnabled, setTranslateLyricsEnabled] = useState(() => {
    try {
      return localStorage.getItem("spotmel.lyricsTranslate") === "1";
    } catch {
      return false;
    }
  });
  const [lyricTranslation, setLyricTranslation] = useState<LyricsTranslation | null>(null);
  const [translationLoading, setTranslationLoading] = useState(false);
  const [translationError, setTranslationError] = useState<string | null>(null);
  const [translationRetryTick, setTranslationRetryTick] = useState(0);
  const activeLyricRef = useRef<HTMLButtonElement | null>(null);
  const lyricsFirstScrollRef = useRef(true);
  const manualLyricScrollUntilRef = useRef(0);

  const currentTrack = player?.currentTrack ?? null;
  const activeTrackKey = currentTrack ? trackKey(currentTrack) : null;

  useEffect(() => {
    setFilterText("");
  }, [view.page, "id" in view ? view.id : "", "folder" in view ? view.folder ?? "" : ""]);

  useEffect(() => {
    setSearchInput(searchQuery);
  }, [searchQuery]);

  useEffect(() => {
    if (view.page !== "lyrics" || !currentTrack) return;
    let cancelled = false;
    lyricsFirstScrollRef.current = true;
    setLyrics(null);
    setLyricTranslation(null);
    setTranslationError(null);
    setLyricsLoading(true);
    api
      .getLyrics(currentTrack)
      .then((res) => {
        if (!cancelled) {
          setLyrics(res);
          setLyricsLoading(false);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLyrics(null);
          setLyricsLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [view.page, activeTrackKey, lyricsRetryTick]);

  const targetLyricsLang = language === "en" ? "en" : "es";
  useEffect(() => {
    if (view.page !== "lyrics" || !translateLyricsEnabled || !currentTrack || !lyrics?.lines?.length) {
      setTranslationLoading(false);
      return;
    }
    let cancelled = false;
    setTranslationLoading(true);
    setTranslationError(null);
    api
      .translateLyrics(
        currentTrack,
        targetLyricsLang,
        lyrics.lines.map((l) => l.text),
      )
      .then((res) => {
        if (!cancelled) {
          setLyricTranslation(res);
          setTranslationLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          const msg = String(err ?? "");
          if (msg.includes("OFFLINE")) {
            setTranslationError(t("lyrics.translateOffline"));
          } else if (msg.includes("QUOTA")) {
            setTranslationError(t("lyrics.translateQuota"));
          } else {
            setTranslationError(t("lyrics.translateError"));
          }
          setTranslationLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [view.page, translateLyricsEnabled, activeTrackKey, targetLyricsLang, lyrics?.lines?.length, translationRetryTick]);

  const toggleTranslateLyrics = () => {
    setTranslateLyricsEnabled((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("spotmel.lyricsTranslate", next ? "1" : "0");
      } catch {
        // ignore storage errors
      }
      if (!next) {
        setTranslationError(null);
      }
      return next;
    });
  };

  const lyricsPosMs = player?.positionMs ?? 0;
  const hasTimedLyrics = Boolean(
    lyrics && (lyrics.synced || lyrics.lines.some((l) => l.timeMs !== null)),
  );
  let activeLyricIdx = -1;
  if (hasTimedLyrics && lyrics?.lines.length) {
    for (let i = 0; i < lyrics.lines.length; i++) {
      const tm = lyrics.lines[i].timeMs;
      if (tm !== null && tm <= lyricsPosMs + 220) activeLyricIdx = i;
    }
  }

  useEffect(() => {
    if (view.page !== "lyrics" || activeLyricIdx < 0) return;
    if (performance.now() < manualLyricScrollUntilRef.current) return;
    const el = activeLyricRef.current;
    if (!el) return;
    el.scrollIntoView({
      behavior: lyricsFirstScrollRef.current ? "auto" : "smooth",
      block: "center",
    });
    lyricsFirstScrollRef.current = false;
  }, [view.page, activeLyricIdx, lyrics?.lines?.length]);

  const handleDragTracks = (e: DragEvent, tracks: Track[], label: string) => {
    setDragPayload({ kind: "tracks", tracks });
    e.dataTransfer.effectAllowed = "copy";
    e.dataTransfer.setData("application/x-spotmel-tracks", JSON.stringify(tracks));
    e.dataTransfer.setData("text/plain", label);
  };

  const playAlbumCard = async (album: AlbumSummary) => {
    try {
      const detail = await api.getAlbumDetail(album.provider, album.id);
      if (detail.tracks.length > 0) {
        const snap = await api.playContext(
          detail.tracks,
          0,
          album.title,
          `album:${album.provider}:${album.id}`,
        );
        setPlayerState(snap);
      }
    } catch (e) {
      showToast(String(e));
    }
  };

  const playPlaylistCard = async (pl: PlaylistSummary) => {
    try {
      const detail = await api.getPlaylistDetail(pl.provider, pl.id);
      if (detail.tracks.length > 0) {
        const snap = await api.playContext(
          detail.tracks,
          0,
          pl.name,
          `playlist:${pl.provider}:${pl.id}`,
        );
        setPlayerState(snap);
      }
    } catch (e) {
      showToast(String(e));
    }
  };

  if (view.page === "settings") {
    return <SettingsView />;
  }

  if (view.page === "profile") {
    return <ProfileView />;
  }

  /* ===========================================================
     1. INICIO (Spotify Mobile Home + Desktop Feed)
     =========================================================== */
  if (view.page === "home") {
    const visibleSections = homeSections.filter((sec) => {
      if (homeChip === "music") {
        return sec.items.some((it) => it.kind === "track" || it.kind === "album");
      }
      if (homeChip === "playlists") {
        return sec.items.some((it) => it.kind === "playlist");
      }
      return true;
    });

    const greeting = getTimeGreeting(language);

    return (
      <div className="view-stack home-view">
        <header className="mobile-home-header">
          <div className="mobile-home-top">
            <div className="mobile-header-left">
              <MobileAvatarButton />
              <div className="mobile-greeting-col">
                <h1>{greeting}</h1>
              </div>
            </div>
            <div className="mobile-header-actions">
              <button
                type="button"
                className="icon-btn"
                aria-label={t("home.changeAtmosphere")}
                onClick={() => setSceneDrawerOpen(true)}
              >
                <Sparkles size={17} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("home.refreshHome")}
                onClick={() => void refreshHome()}
                disabled={homeLoading}
              >
                <RefreshCw size={17} className={homeLoading ? "spin" : ""} />
              </button>
            </div>
          </div>

          <div className="chip-scroll-row" role="tablist" aria-label={t("home.filtersAria")}>
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "all"}
              className="chip"
              onClick={() => setHomeChip("all")}
            >
              {t("home.chip.all")}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "music"}
              className="chip"
              onClick={() => setHomeChip("music")}
            >
              {t("home.chip.music")}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "playlists"}
              className="chip"
              onClick={() => setHomeChip("playlists")}
            >
              {t("home.chip.playlists")}
            </button>
          </div>
        </header>

        <section className="hero-banner hide-mobile">
          <div>
            <h1>{greeting}</h1>
          </div>
          <button
            type="button"
            className="pill-btn"
            onClick={() => void refreshHome()}
            disabled={homeLoading}
          >
            <RefreshCw size={14} className={homeLoading ? "spin" : ""} /> {t("home.refresh")}
          </button>
        </section>

        <section className="quick-grid" aria-label={t("home.quickGridAria")}>
          <button type="button" className="quick-tile" onClick={() => navigate({ page: "liked" })}>
            <span className="quick-art liked-badge">
              <Heart size={19} fill="currentColor" />
            </span>
            <strong>{t("side.likedSongs")}</strong>
          </button>
          {playlists.slice(0, 7).map((pl) => (
            <button
              key={`${pl.provider}:${pl.id}`}
              type="button"
              className="quick-tile"
              onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
            >
              {pl.coverUrl ? (
                <CoverImage size={64} src={pl.coverUrl} alt="" className="quick-art" />
              ) : (
                <span className="quick-art fallback">
                  <ListMusic size={19} />
                </span>
              )}
              <strong>{pl.name}</strong>
            </button>
          ))}
        </section>

        {(networkOffline || settings?.offlineMode) && (
          <div className="offline-notice">
            <CloudOff size={18} />
            <div>
              <strong>
                {networkOffline ? t("home.offlineAutoTitle") : t("home.offlineActiveTitle")}
              </strong>
              <p>{t("home.offlineDesc")}</p>
            </div>
            <button
              type="button"
              className="secondary-btn"
              onClick={() => navigate({ page: "liked" })}
            >
              {t("lib.likedTitle")}
            </button>
          </div>
        )}

        {(networkOffline || settings?.offlineMode) &&
          downloads.some((d) => d.status === "completed") && (
            <section className="shelf-section">
              <h2>{t("home.readyOffline")}</h2>
              <TrackList
                tracks={downloads
                  .filter((d) => d.status === "completed")
                  .map((d) => ({
                    id: d.trackId,
                    provider: d.provider,
                    title: d.title,
                    artists: [{ id: "", name: d.artist }],
                    album: d.album ? { id: "", name: d.album, coverUrl: d.coverUrl } : null,
                    durationMs: d.durationMs,
                    coverUrl: d.coverUrl,
                    isrc: null,
                    explicit: false,
                    externalUri: null,
                    localPath: d.filePath,
                    ytVideoId: null,
                  }))}
                contextLabel={t("home.offlineDownloadsCtx")}
                contextUri="liked"
                hideHeader
              />
            </section>
          )}

        {visibleSections.map((sec) => (
          <section key={sec.title} className="shelf-section">
            <h2>{sec.title}</h2>
            <div className="card-grid mobile-carousel">
              {sec.items.map((card, i) => {
                if (card.kind === "track") {
                  const t = card.item;
                  return (
                    <div
                      key={`${t.id}-${i}`}
                      className="media-card"
                      draggable
                      onDragStart={(e) => handleDragTracks(e, [t], t.title)}
                      onClick={() => void api.playContext([t], 0, sec.title).then(setPlayerState)}
                    >
                      <div className="card-art-wrap">
                        {t.coverUrl ? (
                          <CoverImage size={160} src={t.coverUrl} alt="" className="card-art" loading="lazy" />
                        ) : (
                          <div className="card-art fallback">
                            <Disc3 size={34} />
                          </div>
                        )}
                        <span className="card-play-fab" aria-hidden="true">
                          <Play size={18} fill="currentColor" />
                        </span>
                      </div>
                      <strong>{t.title}</strong>
                      <span>{t.artists.map((a) => a.name).join(", ")}</span>
                    </div>
                  );
                }

                if (card.kind === "album") {
                  const al = card.item;
                  return (
                    <div
                      key={`${al.id}-${i}`}
                      className="media-card"
                      onClick={() => navigate({ page: "album", provider: al.provider, id: al.id })}
                    >
                      <div className="card-art-wrap">
                        {al.coverUrl ? (
                          <CoverImage size={160} src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                        ) : (
                          <div className="card-art fallback">
                            <Disc3 size={34} />
                          </div>
                        )}
                        <button
                          type="button"
                          className="card-play-fab"
                          aria-label={t("home.playItem", { name: al.title })}
                          onClick={(e) => {
                            e.stopPropagation();
                            void playAlbumCard(al);
                          }}
                        >
                          <Play size={18} fill="currentColor" />
                        </button>
                      </div>
                      <strong>{al.title}</strong>
                      <span>{al.artists.map((a) => a.name).join(", ") || t("home.albumFallback")}</span>
                    </div>
                  );
                }

                if (card.kind === "playlist") {
                  const pl = card.item;
                  return (
                    <div
                      key={`${pl.id}-${i}`}
                      className="media-card"
                      onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
                    >
                      <div className="card-art-wrap">
                        {pl.coverUrl ? (
                          <CoverImage size={160} src={pl.coverUrl} alt="" className="card-art" loading="lazy" />
                        ) : (
                          <div className="card-art fallback">
                            <ListMusic size={34} />
                          </div>
                        )}
                        <button
                          type="button"
                          className="card-play-fab"
                          aria-label={t("home.playItem", { name: pl.name })}
                          onClick={(e) => {
                            e.stopPropagation();
                            void playPlaylistCard(pl);
                          }}
                        >
                          <Play size={18} fill="currentColor" />
                        </button>
                      </div>
                      <strong>{pl.name}</strong>
                      <span>{pl.owner ?? "Playlist"}</span>
                    </div>
                  );
                }

                const ar = card.item;
                return (
                  <div
                    key={`${ar.id}-${i}`}
                    className="media-card"
                    onClick={() => navigate({ page: "artist", provider: ar.provider, id: ar.id })}
                  >
                    <div className="card-art-wrap">
                      {ar.coverUrl ? (
                        <CoverImage size={160} src={ar.coverUrl} alt="" className="card-art round" loading="lazy" />
                      ) : (
                        <div className="card-art round fallback">
                          <Disc3 size={34} />
                        </div>
                      )}
                    </div>
                    <strong>{ar.name}</strong>
                    <span>{ar.subtitle ?? t("home.artistFallback")}</span>
                  </div>
                );
              })}
            </div>
          </section>
        ))}
      </div>
    );
  }

  /* ===========================================================
     2. BUSCAR
     =========================================================== */
  if (view.page === "search") {
    const onSearchSubmit = (e: FormEvent) => {
      e.preventDefault();
      if (searchInput.trim()) {
        void runSearch(searchInput);
      }
    };

    const showResults = Boolean(searchQuery.trim() && (searchLoading || searchResult));

    return (
      <div className="view-stack">
        <header className="mobile-section-header">
          <div className="mobile-header-left">
            <MobileAvatarButton />
            <h1>{t("search.title")}</h1>
          </div>
        </header>

        <form className="search-white-form" onSubmit={onSearchSubmit} role="search">
          <Search size={19} className="search-white-icon" aria-hidden="true" />
          <input
            type="search"
            value={searchInput}
            onChange={(e) => {
              setSearchInput(e.target.value);
              if (!e.target.value.trim()) {
                useSpotMelStore.setState({ searchQuery: "", searchResult: null });
              }
            }}
            placeholder={t("top.searchPlaceholder")}
            aria-label={t("top.searchAria")}
          />
          {searchInput && (
            <button
              type="button"
              className="search-white-clear"
              aria-label={t("top.clearSearch")}
              onClick={() => {
                setSearchInput("");
                useSpotMelStore.setState({ searchQuery: "", searchResult: null });
              }}
            >
              <X size={17} />
            </button>
          )}
        </form>

        {settings && (
          <div className="chip-scroll-row" style={{ marginTop: 8 }}>
            {settings.spotifyLoggedIn && (
              <button
                type="button"
                className="chip"
                aria-pressed={settings.metadataProvider === "spotify"}
                style={
                  settings.metadataProvider === "spotify"
                    ? { background: "var(--accent)", color: "#0b0d12", fontWeight: 700 }
                    : undefined
                }
                onClick={() => void switchProvider("spotify")}
              >
                Spotify
              </button>
            )}
            <button
              type="button"
              className="chip"
              aria-pressed={settings.metadataProvider === "ytmusic"}
              style={
                settings.metadataProvider === "ytmusic"
                  ? { background: "var(--accent)", color: "#0b0d12", fontWeight: 700 }
                  : undefined
              }
              onClick={() => void switchProvider("ytmusic")}
            >
              YouTube Music
            </button>
          </div>
        )}

        {!showResults ? (
          <>
            {recentSearches.length > 0 && (
              <section className="shelf-section">
                <div className="queue-section-header">
                  <h2>{t("top.recentSearches")}</h2>
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => {
                      void api.clearRecentSearches();
                      useSpotMelStore.setState({ recentSearches: [] });
                    }}
                  >
                    {t("top.clear")}
                  </button>
                </div>
                <div className="chip-scroll-row">
                  {recentSearches.map((q) => (
                    <button
                      key={q}
                      type="button"
                      className="chip"
                      onClick={() => {
                        setSearchInput(q);
                        void runSearch(q);
                      }}
                    >
                      {q}
                    </button>
                  ))}
                </div>
              </section>
            )}

            <section className="shelf-section">
              <h2>{t("search.exploreAll")}</h2>
              <div className="explore-grid">
                {browseCategories.map((cat) => (
                  <button
                    key={cat.label}
                    type="button"
                    className="explore-tile"
                    onClick={() => {
                      setSearchInput(cat.query);
                      void runSearch(cat.query);
                    }}
                  >
                    <img
                      src={PIXEL_SCENE_ASSETS[cat.scene]}
                      alt=""
                      className="explore-tile-bg"
                      loading="lazy"
                    />
                    <span
                      className="explore-tile-scrim"
                      style={{
                        background: `linear-gradient(160deg, ${cat.tint} 0%, rgba(8, 9, 12, 0.88) 100%)`,
                      }}
                      aria-hidden="true"
                    />
                    <span className="explore-tag">{cat.tag}</span>
                    <strong>{cat.label}</strong>
                  </button>
                ))}
              </div>
            </section>
          </>
        ) : (
          <>
            <div className="chip-scroll-row">
              {[
                ["all", t("search.tab.all")],
                ["tracks", t("search.tab.tracks")],
                ["albums", t("search.tab.albums")],
                ["artists", t("search.tab.artists")],
                ["playlists", t("search.tab.playlists")],
              ].map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className="chip"
                  aria-selected={searchTab === id}
                  onClick={() => setSearchTab(id as typeof searchTab)}
                >
                  {label}
                </button>
              ))}
            </div>

            {searchLoading ? (
              <SpotMelLoader label={t("search.loading")} />
            ) : !searchResult ? null : (
              <>
                {(searchTab === "all" || searchTab === "tracks") && searchResult.tracks.length > 0 && (
                  <section className="shelf-section">
                    <h2>{t("search.tab.tracks")}</h2>
                    <TrackList
                      tracks={searchTab === "all" ? searchResult.tracks.slice(0, 10) : searchResult.tracks}
                      contextLabel={t("search.contextPrefix", { query: searchQuery })}
                      hideHeader
                    />
                  </section>
                )}

                {(searchTab === "all" || searchTab === "artists") && searchResult.artists.length > 0 && (
                  <section className="shelf-section">
                    <h2>{t("search.tab.artists")}</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.artists.map((ar) => (
                        <div
                          key={ar.id}
                          className="media-card"
                          onClick={() => navigate({ page: "artist", provider: ar.provider, id: ar.id })}
                        >
                          {ar.coverUrl ? (
                            <CoverImage size={160} src={ar.coverUrl} alt="" className="card-art round" loading="lazy" />
                          ) : (
                            <div className="card-art round fallback">
                              <Disc3 size={30} />
                            </div>
                          )}
                          <strong>{ar.name}</strong>
                          <span>{t("home.artistFallback")}</span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {(searchTab === "all" || searchTab === "albums") && searchResult.albums.length > 0 && (
                  <section className="shelf-section">
                    <h2>{t("search.tab.albums")}</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.albums.map((al) => (
                        <div
                          key={al.id}
                          className="media-card"
                          onClick={() => navigate({ page: "album", provider: al.provider, id: al.id })}
                        >
                          <div className="card-art-wrap">
                            {al.coverUrl ? (
                              <CoverImage size={160} src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                            ) : (
                              <div className="card-art fallback">
                                <Disc3 size={30} />
                              </div>
                            )}
                            <button
                              type="button"
                              className="card-play-fab"
                              aria-label={t("home.playItem", { name: al.title })}
                              onClick={(e) => {
                                e.stopPropagation();
                                void playAlbumCard(al);
                              }}
                            >
                              <Play size={18} fill="currentColor" />
                            </button>
                          </div>
                          <strong>{al.title}</strong>
                          <span>{al.artists.map((a) => a.name).join(", ") || al.releaseDate || t("home.albumFallback")}</span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {(searchTab === "all" || searchTab === "playlists") && searchResult.playlists.length > 0 && (
                  <section className="shelf-section">
                    <h2>{t("search.tab.playlists")}</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.playlists.map((pl) => (
                        <div
                          key={pl.id}
                          className="media-card"
                          onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
                        >
                          <div className="card-art-wrap">
                            {pl.coverUrl ? (
                              <CoverImage size={160} src={pl.coverUrl} alt="" className="card-art" loading="lazy" />
                            ) : (
                              <div className="card-art fallback">
                                <ListMusic size={30} />
                              </div>
                            )}
                            <button
                              type="button"
                              className="card-play-fab"
                              aria-label={t("home.playItem", { name: pl.name })}
                              onClick={(e) => {
                                e.stopPropagation();
                                void playPlaylistCard(pl);
                              }}
                            >
                              <Play size={18} fill="currentColor" />
                            </button>
                          </div>
                          <strong>{pl.name}</strong>
                          <span>{pl.owner ?? "Playlist"}</span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}
              </>
            )}
          </>
        )}
      </div>
    );
  }

  /* ===========================================================
     3. TU BIBLIOTECA (Spotify clean: solo Tus Me Gusta + Playlists)
     =========================================================== */
  if (view.page === "library") {
    const completedCount = downloads.filter((d) => d.status === "completed").length;
    const searchLower = stripAccentsLower(librarySearch);
    const localFolderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder")).filter(
      (g) => !searchLower || stripAccentsLower(g.name).includes(searchLower),
    );
    const filteredPlaylists = playlists.filter((pl) => {
      if (
        libraryFilter === "offline" &&
        !syncedCollections.includes(`playlist:${pl.provider}:${pl.id}`)
      ) {
        return false;
      }
      if (searchLower) {
        return stripAccentsLower(pl.name).includes(searchLower);
      }
      return true;
    });
    const filters: { id: LibraryFilter; label: string }[] = [
      { id: "all", label: t("side.all") },
      { id: "playlists", label: t("side.playlists") },
      { id: "offline", label: t("side.downloads") },
    ];

    return (
      <div className="view-stack">
        <header className="mobile-section-header">
          <div className="mobile-header-left">
            <MobileAvatarButton />
            <h1>{t("lib.title")}</h1>
          </div>
          <div className="mobile-header-actions">
            <button
              type="button"
              className="icon-btn"
              aria-label={t("lib.filterBtn")}
              onClick={() => setLibSearchOpen((v) => !v)}
            >
              <Search size={20} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label={t("lib.createBtn")}
              onClick={() => openCreatePlaylist([])}
            >
              <Plus size={22} />
            </button>
          </div>
        </header>

        {libSearchOpen && (
          <input
            type="search"
            className="inline-filter full-width"
            value={librarySearch}
            onChange={(e) => setLibrarySearch(e.target.value)}
            placeholder={t("lib.filterPlaceholder")}
            autoFocus
          />
        )}

        <div className="chip-scroll-row" role="tablist">
          {filters.map((f) => (
            <button
              key={f.id}
              type="button"
              role="tab"
              aria-selected={libraryFilter === f.id}
              className="chip"
              onClick={() => setLibraryFilter(f.id)}
            >
              {f.label}
            </button>
          ))}
        </div>

        <div className="library-sort-bar">
          <span className="muted-label">{t("lib.recents")}</span>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("lib.toggleViewAria")}
            onClick={() => setLibraryViewMode(libraryViewMode === "list" ? "grid" : "list")}
          >
            {libraryViewMode === "list" ? <LayoutGrid size={17} /> : <List size={17} />}
          </button>
        </div>

        <div className={libraryViewMode === "grid" ? "library-grid-view" : "library-flat-list"}>
          {libraryFilter !== "offline" && (
            <button
              type="button"
              className="spotify-lib-item"
              onClick={() => navigate({ page: "liked" })}
            >
              <span className="spotify-lib-art liked-badge">
                <Heart size={24} fill="currentColor" />
              </span>
              <span className="spotify-lib-meta">
                <strong>{t("lib.likedTitle")}</strong>
                <span>
                  <Pin size={12} className="pin-accent" />
                  {completedCount > 0 && (
                    <span className="downloaded-badge-circle xs" aria-hidden="true">
                      <ArrowDown size={9} strokeWidth={3} />
                    </span>
                  )}
                  {t("lib.likedSubtitle", { count: likedTracks.length })}
                  {completedCount > 0 ? t("lib.downloadedSuffix", { count: completedCount }) : ""}
                </span>
              </span>
            </button>
          )}

          {libraryFilter === "offline" && completedCount + localTracks.length > 0 && (
            <button
              type="button"
              className="spotify-lib-item"
              onClick={() => navigate({ page: "downloads" })}
            >
              <span className="spotify-lib-art fallback">
                <ArrowDown size={22} />
              </span>
              <span className="spotify-lib-meta">
                <strong>{t("lib.downloadedTracksTitle")}</strong>
                <span>{t("lib.downloadedTracksSub", { count: completedCount + localTracks.length })}</span>
              </span>
            </button>
          )}

          {libraryFilter === "offline" &&
            completedCount === 0 &&
            localTracks.length === 0 &&
            filteredPlaylists.length === 0 && (
              <p className="muted-text" style={{ padding: "12px 4px" }}>
                {t("lib.noDownloadsYet")}
              </p>
            )}

          {(libraryFilter === "all" ||
            (libraryFilter === "offline" && localTracks.length > 0)) && (
            <>
              <button
                type="button"
                className="spotify-lib-item"
                onClick={() => navigate({ page: "localFiles" })}
              >
                <span className="spotify-lib-art fallback">
                  <HardDrive size={22} />
                </span>
                <span className="spotify-lib-meta">
                  <strong>{t("side.localFiles")}</strong>
                  <span>{t("side.localFilesSub", { count: localTracks.length })}</span>
                </span>
              </button>

              {localFolderGroups.map((group) => (
                <button
                  key={`local-folder:${group.name}`}
                  type="button"
                  className="spotify-lib-item"
                  onClick={() => navigate({ page: "localFiles", folder: group.name })}
                >
                  {group.coverUrl ? (
                    <CoverImage size={160} src={group.coverUrl} alt="" className="spotify-lib-art" />
                  ) : (
                    <span className="spotify-lib-art fallback">
                      <FolderOpen size={22} />
                    </span>
                  )}
                  <span className="spotify-lib-meta">
                    <strong>{group.name}</strong>
                    <span>{t("local.folderPlaylistSub", { count: group.tracks.length })}</span>
                  </span>
                </button>
              ))}
            </>
          )}

          {filteredPlaylists.map((pl) => (
            <button
              key={`${pl.provider}:${pl.id}`}
              type="button"
              className="spotify-lib-item"
              onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
            >
              {pl.coverUrl ? (
                <CoverImage size={160} src={pl.coverUrl} alt="" className="spotify-lib-art" />
              ) : (
                <span className="spotify-lib-art fallback">
                  <ListMusic size={22} />
                </span>
              )}
              <span className="spotify-lib-meta">
                <strong>{pl.name}</strong>
                <span>
                  Playlist
                  {pl.isLocal
                    ? " · Local"
                    : pl.provider === "ytmusic"
                      ? " · YouTube Music"
                      : " · Spotify"}
                  {pl.trackCount != null ? t("lib.playlistCountSuffix", { count: pl.trackCount }) : ""}
                </span>
              </span>
            </button>
          ))}
        </div>
      </div>
    );
  }

  /* ===========================================================
     4a. DESCARGAS / TODO EL AUDIO OFFLINE (Descargas + Música local)
     =========================================================== */
  if (view.page === "downloads") {
    const completedDownloads = downloads.filter((d) => d.status === "completed");
    const offlineSeen = new Set<string>();
    const offlineTracks: Track[] = [];
    for (const d of completedDownloads) {
      if (offlineSeen.has(d.trackKey)) continue;
      offlineSeen.add(d.trackKey);
      const existing = likedTracks.find((tr) => trackKey(tr) === d.trackKey);
      if (existing) {
        offlineTracks.push(existing);
      } else {
        offlineTracks.push({
          id: d.trackId,
          provider: d.provider,
          title: d.title,
          artists: [{ id: "", name: d.artist }],
          album: d.album ? { id: "", name: d.album, coverUrl: d.coverUrl } : null,
          durationMs: d.durationMs,
          coverUrl: d.coverUrl,
          isrc: null,
          explicit: false,
          externalUri: null,
          localPath: d.filePath,
          ytVideoId: null,
        });
      }
    }
    for (const lt of localTracks) {
      const k = trackKey(lt);
      if (offlineSeen.has(k)) continue;
      offlineSeen.add(k);
      offlineTracks.push(lt);
    }

    const q = stripAccentsLower(filterText);
    const filtered = q
      ? offlineTracks.filter((tr) =>
          stripAccentsLower(
            `${tr.title} ${tr.artists.map((a) => a.name).join(" ")} ${tr.album?.name ?? ""}`,
          ).includes(q),
        )
      : offlineTracks;

    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          <div className="collection-art fallback hide-mobile">
            <ArrowDown size={48} />
          </div>
          <div className="collection-meta">
            <h1>{t("lib.downloadedTracksTitle")}</h1>
            <p>{t("lib.downloadedTracksSub", { count: offlineTracks.length })}</p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <button
              type="button"
              className="icon-btn"
              title={t("local.shuffle")}
              aria-label={t("local.shuffle")}
              disabled={filtered.length === 0}
              onClick={() => {
                const startIdx = Math.floor(Math.random() * filtered.length);
                void api
                  .playContext(
                    filtered,
                    startIdx,
                    t("lib.downloadedTracksTitle"),
                    "downloads",
                    "classic",
                  )
                  .then((snap) => {
                    setPlayerState(snap);
                    showToast(t("player.shuffleListToast"));
                  });
              }}
            >
              <Shuffle
                size={20}
                className={
                  player?.contextUri === "downloads" && player?.shuffleMode !== "off"
                    ? "accent-text"
                    : ""
                }
              />
            </button>

            <input
              type="search"
              className="inline-filter"
              placeholder={t("liked.searchPlaceholder")}
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label={t("local.playAll")}
            disabled={filtered.length === 0}
            onClick={() =>
              void api
                .playContext(filtered, 0, t("lib.downloadedTracksTitle"), "downloads")
                .then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        {offlineTracks.length === 0 ? (
          <p className="muted-text" style={{ padding: "12px 4px" }}>
            {t("lib.noDownloadsYet")}
          </p>
        ) : (
          <TrackList
            tracks={filtered}
            contextLabel={t("lib.downloadedTracksTitle")}
            contextUri="downloads"
          />
        )}
      </div>
    );
  }

  /* ===========================================================
     4b. TUS ME GUSTA
     =========================================================== */
  if (view.page === "liked") {
    const isSynced = syncedCollections.includes("liked");
    const completedDownloads = downloads.filter((d) => d.status === "completed");
    const downloadedKeys = new Set(completedDownloads.map((d) => d.trackKey));

    const qLiked = stripAccentsLower(filterText);
    const filtered = qLiked
      ? likedTracks.filter((tr) =>
          stripAccentsLower(`${tr.title} ${tr.artists.map((a) => a.name).join(" ")} ${tr.album?.name ?? ""}`).includes(qLiked),
        )
      : likedTracks;
    const likedDownloadedCount = likedTracks.filter((tr) => downloadedKeys.has(trackKey(tr))).length;
    const likedActiveCount = downloads.filter(
      (d) => d.status === "downloading" || d.status === "waiting",
    ).length;
    const likedProgress =
      likedTracks.length > 0 ? likedDownloadedCount / likedTracks.length : 0;
    const likedAllDone =
      isSynced && likedTracks.length > 0 && likedDownloadedCount >= likedTracks.length && likedActiveCount === 0;
    const likedDownloading = likedActiveCount > 0;

    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero liked">
          <div className="collection-art liked-badge hide-mobile">
            <Heart size={52} fill="currentColor" />
          </div>
          <div className="collection-meta">
            <h1>{t("lib.likedTitle")}</h1>
            <p>
              {t("pl.tracksCount", { count: likedTracks.length })}
              {likedDownloadedCount > 0
                ? t("lib.downloadedSuffix", { count: likedDownloadedCount })
                : settings?.autoDownloadLiked
                  ? t("liked.autoDlActive")
                  : ""}
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <DownloadRingButton
              isSynced={isSynced}
              isDownloading={likedDownloading}
              progress={likedProgress}
              allDone={likedAllDone}
              title={
                likedDownloading
                  ? t("liked.dlProgress", { pct: Math.round(likedProgress * 100) })
                  : likedAllDone
                    ? t("liked.dlDone")
                    : t("liked.dlAction")
              }
              onClick={() =>
                void api.toggleCollectionSync("liked", !isSynced, likedTracks).then(async () => {
                  await refreshDownloads();
                  showToast(!isSynced ? t("liked.dlToastOn") : t("liked.dlToastOff"));
                })
              }
            />

            <button
              type="button"
              className="icon-btn"
              title={t("liked.shuffleTitle")}
              aria-label={t("liked.shuffleAria")}
              disabled={filtered.length === 0}
              onClick={() => {
                if (player?.contextUri === "liked" && player?.currentTrack) {
                  void api.cycleShuffle().then((snap) => {
                    setPlayerState(snap);
                    showToast(
                      snap.shuffleMode === "off"
                        ? t("player.shuffleOffToast")
                        : snap.shuffleMode === "smart_shuffle"
                          ? t("player.shuffleRecsToast")
                          : t("player.shuffleListToast"),
                    );
                  });
                } else {
                  const startIdx = Math.floor(Math.random() * filtered.length);
                  void api
                    .playContext(filtered, startIdx, t("side.likedSongs"), "liked", "classic")
                    .then((snap) => {
                      setPlayerState(snap);
                      showToast(t("player.shuffleListToast"));
                    });
                }
              }}
            >
              {player?.contextUri === "liked" && player?.shuffleMode === "smart_shuffle" ? (
                <Sparkles size={20} className="accent-text" />
              ) : (
                <Shuffle
                  size={20}
                  className={
                    player?.contextUri === "liked" && player?.shuffleMode !== "off"
                      ? "accent-text"
                      : ""
                  }
                />
              )}
            </button>

            <input
              type="search"
              className="inline-filter"
              placeholder={t("liked.searchPlaceholder")}
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label={t("liked.playAria")}
            disabled={filtered.length === 0}
            onClick={() =>
              void api.playContext(filtered, 0, t("side.likedSongs"), "liked").then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        <TrackList tracks={filtered} contextLabel={t("side.likedSongs")} contextUri="liked" />
      </div>
    );
  }

  /* ===========================================================
     5. PLAYLIST DETAIL
     =========================================================== */
  if (view.page === "playlist") {
    if (detailLoading || !activePlaylist) {
      return <SpotMelLoader label={t("pl.loading")} />;
    }
    const { summary, tracks } = activePlaylist;
    const colKey = `playlist:${summary.provider}:${summary.id}`;
    const isSynced = syncedCollections.includes(colKey);
    const dlByKey = new Map(downloads.map((d) => [d.trackKey, d]));
    const plCompleted = tracks.filter((t) => dlByKey.get(trackKey(t))?.status === "completed").length;
    const plActive = tracks.some((t) => {
      const st = dlByKey.get(trackKey(t))?.status;
      return st === "downloading" || st === "waiting";
    });
    const plProgress = tracks.length > 0 ? plCompleted / tracks.length : 0;
    const plAllDone = isSynced && tracks.length > 0 && plCompleted >= tracks.length && !plActive;
    const qPl = stripAccentsLower(filterText);
    const filtered = qPl
      ? tracks.filter((t) =>
          stripAccentsLower(`${t.title} ${t.artists.map((a) => a.name).join(" ")}`).includes(qPl),
        )
      : tracks;

    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <CoverImage size={360} src={summary.coverUrl} alt={summary.name} className="collection-art" />
          ) : (
            <div className="collection-art fallback">
              <ListMusic size={48} />
            </div>
          )}
          <div className="collection-meta">
            <h1>{summary.name}</h1>
            <p>
              {summary.owner ?? "SpotMel"} · {t("pl.tracksCount", { count: tracks.length })}
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <DownloadRingButton
              isSynced={isSynced}
              isDownloading={plActive}
              progress={plProgress}
              allDone={plAllDone}
              title={
                plActive
                  ? t("liked.dlProgress", { pct: Math.round(plProgress * 100) })
                  : plAllDone
                    ? t("pl.dlActive")
                    : t("pl.dlAction")
              }
              onClick={() =>
                void api.toggleCollectionSync(colKey, !isSynced, tracks).then(async () => {
                  await refreshDownloads();
                  showToast(!isSynced ? t("pl.dlToastOn") : t("pl.dlToastOff"));
                })
              }
            />

            <button
              type="button"
              className="icon-btn"
              title={t("liked.shuffleTitle")}
              aria-label={t("liked.shuffleAria")}
              disabled={filtered.length === 0}
              onClick={() => {
                if (player?.contextUri === colKey && player?.currentTrack) {
                  void api.cycleShuffle().then((snap) => {
                    setPlayerState(snap);
                    showToast(
                      snap.shuffleMode === "off"
                        ? t("player.shuffleOffToast")
                        : snap.shuffleMode === "smart_shuffle"
                          ? t("player.shuffleRecsToast")
                          : t("player.shuffleListToast"),
                    );
                  });
                } else {
                  const startIdx = Math.floor(Math.random() * filtered.length);
                  void api
                    .playContext(filtered, startIdx, summary.name, colKey, "classic")
                    .then((snap) => {
                      setPlayerState(snap);
                      showToast(t("player.shuffleListToast"));
                    });
                }
              }}
            >
              {player?.contextUri === colKey && player?.shuffleMode === "smart_shuffle" ? (
                <Sparkles size={20} className="accent-text" />
              ) : (
                <Shuffle
                  size={20}
                  className={
                    player?.contextUri === colKey && player?.shuffleMode !== "off"
                      ? "accent-text"
                      : ""
                  }
                />
              )}
            </button>

            {summary.isLocal && (
              <button
                type="button"
                className="icon-btn"
                title={t("pl.delete")}
                onClick={() => {
                  void api.deleteLocalPlaylist(summary.id).then(async () => {
                    await refreshLibrary();
                    navigate({ page: "home" });
                    showToast(t("pl.deleted"));
                  });
                }}
              >
                <Trash2 size={19} />
              </button>
            )}

            <button
              type="button"
              className="secondary-btn"
              disabled={tracks.length === 0}
              onClick={() =>
                void api
                  .addTracksToLiked(tracks)
                  .then((added) =>
                    showToast(
                      added > 0
                        ? t("pl.addedToLiked", { count: added })
                        : t("pl.allAlreadyLiked"),
                    ),
                  )
                  .catch((err) => showToast(String(err)))
              }
            >
              <Heart size={15} /> {t("pl.addToLiked")}
            </button>

            {summary.provider === "ytmusic" && !summary.isLocal && (
              <button
                type="button"
                className="secondary-btn"
                disabled={tracks.length === 0}
                onClick={() =>
                  void api
                    .createPlaylist(summary.name, tracks, false)
                    .then(async () => {
                      await refreshLibrary();
                      showToast(t("pl.importedLocal", { name: summary.name }));
                    })
                    .catch((err) => showToast(String(err)))
                }
              >
                <Plus size={15} /> {t("pl.importToSpotMel")}
              </button>
            )}

            <input
              type="search"
              className="inline-filter"
              placeholder={t("pl.filterPlaceholder")}
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label={t("pl.playAria")}
            disabled={filtered.length === 0}
            onClick={() =>
              void api.playContext(filtered, 0, summary.name, colKey).then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        <TrackList tracks={filtered} contextLabel={summary.name} contextUri={colKey} />
      </div>
    );
  }

  /* ===========================================================
     6. ÁLBUM & ARTISTA
     =========================================================== */
  if (view.page === "album") {
    if (detailLoading || !activeAlbum) {
      return <SpotMelLoader label={t("album.loading")} />;
    }
    const { summary, tracks } = activeAlbum;
    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <CoverImage size={360} src={summary.coverUrl} alt={summary.title} className="collection-art" />
          ) : (
            <div className="collection-art fallback">
              <Disc3 size={48} />
            </div>
          )}
          <div className="collection-meta">
            <h1>{summary.title}</h1>
            <p>
              {summary.artists.map((a) => a.name).join(", ")} · {t("album.tracksCount", { count: tracks.length })}
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <button
              type="button"
              className="download-circle-btn"
              title={t("album.download")}
              aria-label={t("album.download")}
              onClick={() =>
                void api.downloadTracks(tracks).then(() => showToast(t("album.downloading")))
              }
            >
              <ArrowDown size={20} />
            </button>
          </div>
          <button
            type="button"
            className="spotify-play-circle"
            aria-label={t("album.playAria")}
            disabled={tracks.length === 0}
            onClick={() =>
              void api
                .playContext(tracks, 0, summary.title, `album:${summary.id}`)
                .then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        <TrackList
          tracks={tracks}
          contextLabel={summary.title}
          contextUri={`album:${summary.id}`}
          showAlbum={false}
        />
      </div>
    );
  }

  if (view.page === "artist") {
    if (detailLoading || !activeArtist) {
      return <SpotMelLoader label={t("artist.loading")} />;
    }
    const { summary, topTracks, albums } = activeArtist;
    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <CoverImage size={360} src={summary.coverUrl} alt={summary.name} className="collection-art round" />
          ) : (
            <div className="collection-art round fallback">
              <Disc3 size={48} />
            </div>
          )}
          <div className="collection-meta">
            <h1>{summary.name}</h1>
            {summary.subtitle && <p>{summary.subtitle}</p>}
          </div>
        </header>

        {topTracks.length > 0 && (
          <section className="shelf-section">
            <h2>{t("artist.popular")}</h2>
            <TrackList
              tracks={topTracks}
              contextLabel={summary.name}
              contextUri={`artist:${summary.id}`}
            />
          </section>
        )}

        {albums.length > 0 && (
          <section className="shelf-section">
            <h2>{t("artist.discography")}</h2>
            <div className="card-grid mobile-carousel">
              {albums.map((al) => (
                <div
                  key={al.id}
                  className="media-card"
                  onClick={() => navigate({ page: "album", provider: al.provider, id: al.id })}
                >
                  {al.coverUrl ? (
                    <CoverImage size={160} src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                  ) : (
                    <div className="card-art fallback">
                      <Disc3 size={30} />
                    </div>
                  )}
                  <strong>{al.title}</strong>
                  <span>{al.releaseDate ?? t("home.albumFallback")}</span>
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
    );
  }

  /* ===========================================================
     6b. ARCHIVOS LOCALES (FLAC / MP3 / Opus)
     =========================================================== */
  if (view.page === "localFiles") {
    const folderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder"));
    const activeFolder = view.folder?.trim() || null;
    const activeGroup = activeFolder
      ? folderGroups.find((g) => g.name.toLowerCase() === activeFolder.toLowerCase()) ?? null
      : null;
    const baseTracks = activeFolder ? (activeGroup?.tracks ?? []) : localTracks;
    const contextLabel = activeFolder ? (activeGroup?.name ?? activeFolder) : t("local.title");
    const contextUri = activeFolder
      ? `localFolder:${activeGroup?.name ?? activeFolder}`
      : "localFiles";

    const q = stripAccentsLower(filterText);
    const filtered = q
      ? baseTracks.filter((tr) =>
          stripAccentsLower(
            `${tr.title} ${tr.artists.map((a) => a.name).join(" ")} ${tr.album?.name ?? ""} ${tr.localFolder ?? ""} ${tr.localPath ?? ""}`,
          ).includes(q),
        )
      : baseTracks;

    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
          <h1>{contextLabel}</h1>
        </div>

        <header className="collection-hero">
          {activeGroup?.coverUrl ? (
            <CoverImage size={360} src={activeGroup.coverUrl} alt="" className="collection-art hide-mobile" />
          ) : (
            <div className="collection-art fallback hide-mobile">
              {activeFolder ? <FolderOpen size={48} /> : <HardDrive size={48} />}
            </div>
          )}
          <div className="collection-meta">
            <h1>{contextLabel}</h1>
            <p>
              {activeFolder
                ? t("local.folderSubtitle", { count: baseTracks.length })
                : t("local.subtitle", { count: localTracks.length })}
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <button
              type="button"
              className="secondary-btn"
              onClick={() =>
                void api
                  .scanLocalFiles()
                  .then((tracks) => {
                    useSpotMelStore.setState({ localTracks: tracks });
                    showToast(t("local.scanDone", { count: tracks.length }));
                  })
                  .catch((err) => showToast(String(err)))
              }
            >
              <RefreshCw size={15} /> {t("local.rescan")}
            </button>

            <button
              type="button"
              className="secondary-btn"
              onClick={() => setLocalFoldersOpen(true)}
            >
              <FolderOpen size={15} /> {t("local.folders")}
            </button>

            <button
              type="button"
              className="icon-btn"
              title={t("local.shuffle")}
              aria-label={t("local.shuffle")}
              disabled={filtered.length === 0}
              onClick={() => {
                const startIdx = Math.floor(Math.random() * filtered.length);
                void api
                  .playContext(filtered, startIdx, contextLabel, contextUri, "classic")
                  .then(setPlayerState);
              }}
            >
              <Shuffle size={20} />
            </button>

            <input
              type="search"
              className="inline-filter"
              placeholder={t("local.searchPlaceholder")}
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label={t("local.playAll")}
            disabled={filtered.length === 0}
            onClick={() =>
              void api.playContext(filtered, 0, contextLabel, contextUri).then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        {folderGroups.length > 0 && (
          <div className="chip-scroll-row" role="tablist" aria-label={t("local.folders")}>
            <button
              type="button"
              role="tab"
              aria-selected={!activeFolder}
              className="chip"
              onClick={() => navigate({ page: "localFiles" })}
            >
              {t("local.allFoldersChip", { count: localTracks.length })}
            </button>
            {folderGroups.map((group) => {
              const selected = activeFolder?.toLowerCase() === group.name.toLowerCase();
              return (
                <button
                  key={group.name}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  className="chip"
                  onClick={() => navigate({ page: "localFiles", folder: group.name })}
                >
                  <FolderOpen size={13} /> {group.name} ({group.tracks.length})
                </button>
              );
            })}
          </div>
        )}

        {localTracks.length === 0 ? (
          <div className="empty-state">
            <p>
              <strong>{t("local.emptyTitle")}</strong>
            </p>
            <p className="muted-text">{t("local.emptyDesc")}</p>
            <button
              type="button"
              className="primary-btn"
              onClick={() => setLocalFoldersOpen(true)}
            >
              <FolderOpen size={16} /> {t("local.goToSettings")}
            </button>
          </div>
        ) : (
          <TrackList tracks={filtered} contextLabel={contextLabel} contextUri={contextUri} />
        )}

        <LocalFoldersModal open={localFoldersOpen} onClose={() => setLocalFoldersOpen(false)} />
      </div>
    );
  }

  /* ===========================================================
     7. LETRAS
     =========================================================== */
  const activeIdx = activeLyricIdx;
  return (
    <div
      className="view-stack lyrics-cinema"
      onTouchStart={() => {
        manualLyricScrollUntilRef.current = performance.now() + 4000;
      }}
      onWheel={() => {
        manualLyricScrollUntilRef.current = performance.now() + 4000;
      }}
    >
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>{t("lyrics.title")}</h1>
      </div>
      <div className="lyrics-cinema-header">
        <Mic2 size={20} />
        <div className="lyrics-cinema-meta">
          <h2>{currentTrack?.title ?? t("lyrics.noTrack")}</h2>
          <p>{currentTrack?.artists.map((a) => a.name).join(", ") ?? t("lyrics.noTrackSub")}</p>
        </div>
        {currentTrack && lyrics?.lines?.length ? (
          <button
            type="button"
            className="lyrics-translate-btn"
            data-active={translateLyricsEnabled}
            onClick={toggleTranslateLyrics}
            disabled={translationLoading}
            aria-pressed={translateLyricsEnabled}
          >
            {translationLoading ? <div className="spinner-xs" /> : <Languages size={15} />}
            <span>
              {translationLoading
                ? t("lyrics.translating")
                : translateLyricsEnabled
                  ? t("lyrics.hideTranslation")
                  : t("lyrics.translate")}
            </span>
          </button>
        ) : null}
      </div>
      {translateLyricsEnabled && !translationLoading && lyricTranslation?.sameLanguage ? (
        <div className="lyrics-translate-notice">{t("lyrics.sameLang")}</div>
      ) : null}
      {translateLyricsEnabled && !translationLoading && translationError ? (
        <div className="lyrics-translate-notice is-error">
          <span>{translationError}</span>
          <button
            type="button"
            className="lyrics-translate-retry"
            onClick={() => setTranslationRetryTick((n) => n + 1)}
          >
            <RefreshCw size={13} /> {t("lyrics.retry")}
          </button>
        </div>
      ) : null}
      {!currentTrack ? (
        <p className="muted-text">{t("lyrics.noTrackHint")}</p>
      ) : lyricsLoading ? (
        <div className="loading-row">
          <div className="spinner-xs" /> {t("lyrics.loading")}
        </div>
      ) : lyrics?.lines?.length ? (
        <div className="lyrics-lines">
          {lyrics.lines.map((line, idx) => {
            const isActive = idx === activeIdx;
            const trLine =
              translateLyricsEnabled && !lyricTranslation?.sameLanguage
                ? lyricTranslation?.lines?.[idx] ?? null
                : null;
            return (
              <button
                key={idx}
                ref={isActive ? activeLyricRef : undefined}
                type="button"
                className="lyric-line"
                data-active={isActive}
                onClick={() => {
                  manualLyricScrollUntilRef.current = 0;
                  if (line.timeMs !== null) {
                    void api.seekTrack(line.timeMs).then(setPlayerState);
                  }
                }}
              >
                <span className="lyric-original">{line.text || "♪"}</span>
                {trLine ? <span className="lyric-translation">{trLine}</span> : null}
              </button>
            );
          })}
        </div>
      ) : (
        <div className="empty-state">
          <pre className="lyrics-plain">{lyrics?.plain ?? t("lyrics.notFound")}</pre>
          <button
            type="button"
            className="secondary-btn"
            style={{ marginTop: 12 }}
            onClick={() => setLyricsRetryTick((n) => n + 1)}
          >
            <RefreshCw size={15} /> {t("lyrics.retry")}
          </button>
        </div>
      )}
    </div>
  );
}
