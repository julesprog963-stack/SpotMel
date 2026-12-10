import { useEffect, useRef, useState, type DragEvent, type FormEvent } from "react";
import {
  ArrowDown,
  CheckCircle2,
  ChevronLeft,
  CloudOff,
  Disc3,
  Heart,
  LayoutGrid,
  List,
  ListMusic,
  Mic2,
  Palette,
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
import { api, trackKey } from "../api";
import spotmelLogo from "../assets/spotmel-logo.png";
import { useSpotMelStore, type LibraryFilter } from "../store/useSpotMelStore";
import type { AlbumSummary, PlaylistSummary, Track } from "../types";
import { PIXEL_SCENE_ASSETS, type ConcretePixelScene } from "./hardware/PixelArtBackdrop";
import { TrackList } from "./TrackList";
import { SettingsView } from "./SettingsView";

const BROWSE_CATEGORIES: {
  label: string;
  tag: string;
  query: string;
  scene: ConcretePixelScene;
  tint: string;
}[] = [
  { label: "Pop Hits", tag: "ÉXITOS", query: "pop hits", scene: "rooftop", tint: "rgba(37, 99, 235, 0.56)" },
  { label: "Regional Mexicano", tag: "CORRIDOS", query: "regional mexicano corridos", scene: "mountains", tint: "rgba(13, 148, 136, 0.56)" },
  { label: "Urbano y Reggaetón", tag: "PERREO", query: "reggaeton urbano latino", scene: "rain", tint: "rgba(219, 39, 119, 0.54)" },
  { label: "Indie en Español", tag: "ALTERNATIVO", query: "indie rock en espanol", scene: "station", tint: "rgba(124, 58, 237, 0.56)" },
  { label: "Rock Clásico", tag: "LEYENDAS", query: "rock en espanol clasicos", scene: "lighthouse", tint: "rgba(180, 83, 9, 0.56)" },
  { label: "Electrónica", tag: "CLUB & CHILL", query: "electronic dance hits", scene: "lake", tint: "rgba(2, 132, 199, 0.56)" },
  { label: "Hip-Hop & Rap", tag: "BARRAS", query: "hip hop rap", scene: "rooftop", tint: "rgba(185, 28, 28, 0.56)" },
  { label: "Románticas", tag: "BALADAS", query: "baladas romanticas", scene: "rain", tint: "rgba(157, 23, 77, 0.56)" },
];

function SpotMelLoader({ label }: { label: string }) {
  return (
    <div className="spotmel-loader" role="status" aria-live="polite">
      <div className="spotmel-loader-ring">
        <img src={spotmelLogo} alt="SpotMel" className="spotmel-loader-logo" />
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

function getTimeGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 12) return "Buenos días";
  if (hour < 19) return "Buenas tardes";
  return "Buenas noches";
}

function MobileAvatarButton() {
  const { settings, setMobileDrawerOpen } = useSpotMelStore();
  const initial = (settings?.spotifyUserName || "S").slice(0, 1).toUpperCase();
  const avatarUrl = settings?.spotifyUserImage;
  return (
    <button
      type="button"
      className="mobile-avatar-btn"
      aria-label="Abrir menú de perfil y estilos"
      onClick={() => setMobileDrawerOpen(true)}
    >
      {avatarUrl ? (
        <img src={avatarUrl} alt={settings?.spotifyUserName || "Perfil"} className="mobile-avatar-img" />
      ) : (
        initial
      )}
    </button>
  );
}

export function MainView() {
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
    toggleThemeStyle,
    networkOffline,
    showToast,
  } = useSpotMelStore();

  const view = history[historyIndex] ?? { page: "home" };
  const [homeChip, setHomeChip] = useState<"all" | "music" | "playlists">("all");
  const [searchTab, setSearchTab] = useState<"all" | "tracks" | "albums" | "artists" | "playlists">("all");
  const [searchInput, setSearchInput] = useState(searchQuery);
  const [likedScope, setLikedScope] = useState<"all" | "downloaded">("all");
  const [filterText, setFilterText] = useState("");
  const [libSearchOpen, setLibSearchOpen] = useState(false);
  const [lyrics, setLyrics] = useState<{ synced: boolean; lines: { timeMs: number | null; text: string }[]; plain: string | null } | null>(null);
  const [lyricsLoading, setLyricsLoading] = useState(false);
  const activeLyricRef = useRef<HTMLButtonElement | null>(null);
  const lyricsFirstScrollRef = useRef(true);
  const manualLyricScrollUntilRef = useRef(0);

  const currentTrack = player?.currentTrack ?? null;
  const activeTrackKey = currentTrack ? trackKey(currentTrack) : null;

  useEffect(() => {
    setFilterText("");
  }, [view.page, "id" in view ? view.id : ""]);

  useEffect(() => {
    setSearchInput(searchQuery);
  }, [searchQuery]);

  useEffect(() => {
    if (view.page !== "lyrics" || !currentTrack) return;
    let cancelled = false;
    lyricsFirstScrollRef.current = true;
    setLyrics(null);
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
  }, [view.page, activeTrackKey]);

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
        const snap = await api.playContext(detail.tracks, 0, album.title, `album:${album.id}`);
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
        const snap = await api.playContext(detail.tracks, 0, pl.name, `playlist:${pl.id}`);
        setPlayerState(snap);
      }
    } catch (e) {
      showToast(String(e));
    }
  };

  if (view.page === "settings") {
    return <SettingsView />;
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

    const greeting = getTimeGreeting();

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
                aria-label="Cambiar paisaje pixel art"
                onClick={() => setSceneDrawerOpen(true)}
              >
                <Sparkles size={17} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label="Actualizar inicio"
                onClick={() => void refreshHome()}
                disabled={homeLoading}
              >
                <RefreshCw size={17} className={homeLoading ? "spin" : ""} />
              </button>
            </div>
          </div>

          <div className="chip-scroll-row" role="tablist" aria-label="Filtros de inicio">
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "all"}
              className="chip"
              onClick={() => setHomeChip("all")}
            >
              Todo
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "music"}
              className="chip"
              onClick={() => setHomeChip("music")}
            >
              Música
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={homeChip === "playlists"}
              className="chip"
              onClick={() => setHomeChip("playlists")}
            >
              Playlists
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
            <RefreshCw size={14} className={homeLoading ? "spin" : ""} /> Actualizar
          </button>
        </section>

        <section className="quick-grid" aria-label="Accesos rápidos">
          <button type="button" className="quick-tile" onClick={() => navigate({ page: "liked" })}>
            <span className="quick-art liked-badge">
              <Heart size={19} fill="currentColor" />
            </span>
            <strong>Tus me gusta</strong>
          </button>
          {playlists.slice(0, 7).map((pl) => (
            <button
              key={`${pl.provider}:${pl.id}`}
              type="button"
              className="quick-tile"
              onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
            >
              {pl.coverUrl ? (
                <img src={pl.coverUrl} alt="" className="quick-art" />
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
                {networkOffline ? "Sin conexión (offline automático)" : "Modo sin conexión activo"}
              </strong>
              <p>Tus canciones descargadas en Tus Me Gusta se reproducen al instante sin internet.</p>
            </div>
            <button
              type="button"
              className="secondary-btn"
              onClick={() => navigate({ page: "liked" })}
            >
              Tus Me Gusta
            </button>
          </div>
        )}

        {(networkOffline || settings?.offlineMode) &&
          downloads.some((d) => d.status === "completed") && (
            <section className="shelf-section">
              <h2>Listas para escuchar sin internet</h2>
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
                contextLabel="Descargas offline"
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
                          <img src={t.coverUrl} alt="" className="card-art" loading="lazy" />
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
                          <img src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                        ) : (
                          <div className="card-art fallback">
                            <Disc3 size={34} />
                          </div>
                        )}
                        <button
                          type="button"
                          className="card-play-fab"
                          aria-label={`Reproducir ${al.title}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            void playAlbumCard(al);
                          }}
                        >
                          <Play size={18} fill="currentColor" />
                        </button>
                      </div>
                      <strong>{al.title}</strong>
                      <span>{al.artists.map((a) => a.name).join(", ") || "Álbum"}</span>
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
                          <img src={pl.coverUrl} alt="" className="card-art" loading="lazy" />
                        ) : (
                          <div className="card-art fallback">
                            <ListMusic size={34} />
                          </div>
                        )}
                        <button
                          type="button"
                          className="card-play-fab"
                          aria-label={`Reproducir ${pl.name}`}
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
                        <img src={ar.coverUrl} alt="" className="card-art round" loading="lazy" />
                      ) : (
                        <div className="card-art round fallback">
                          <Disc3 size={34} />
                        </div>
                      )}
                    </div>
                    <strong>{ar.name}</strong>
                    <span>{ar.subtitle ?? "Artista"}</span>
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
            <h1>Buscar</h1>
          </div>
          <button type="button" className="icon-btn" onClick={() => void toggleThemeStyle()} aria-label="Cambiar tema">
            <Palette size={19} />
          </button>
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
            placeholder="¿Qué quieres escuchar?"
            aria-label="Buscar canciones, álbumes o artistas"
          />
          {searchInput && (
            <button
              type="button"
              className="search-white-clear"
              aria-label="Limpiar búsqueda"
              onClick={() => {
                setSearchInput("");
                useSpotMelStore.setState({ searchQuery: "", searchResult: null });
              }}
            >
              <X size={17} />
            </button>
          )}
        </form>

        {!showResults ? (
          <>
            {recentSearches.length > 0 && (
              <section className="shelf-section">
                <div className="queue-section-header">
                  <h2>Búsquedas recientes</h2>
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => {
                      void api.clearRecentSearches();
                      useSpotMelStore.setState({ recentSearches: [] });
                    }}
                  >
                    Borrar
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
              <h2>Explorar todo</h2>
              <div className="explore-grid">
                {BROWSE_CATEGORIES.map((cat) => (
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
                ["all", "Todo"],
                ["tracks", "Canciones"],
                ["albums", "Álbumes"],
                ["artists", "Artistas"],
                ["playlists", "Playlists"],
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
              <SpotMelLoader label="Buscando música..." />
            ) : !searchResult ? null : (
              <>
                {(searchTab === "all" || searchTab === "tracks") && searchResult.tracks.length > 0 && (
                  <section className="shelf-section">
                    <h2>Canciones</h2>
                    <TrackList
                      tracks={searchTab === "all" ? searchResult.tracks.slice(0, 10) : searchResult.tracks}
                      contextLabel={`Búsqueda: ${searchQuery}`}
                      hideHeader
                    />
                  </section>
                )}

                {(searchTab === "all" || searchTab === "artists") && searchResult.artists.length > 0 && (
                  <section className="shelf-section">
                    <h2>Artistas</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.artists.map((ar) => (
                        <div
                          key={ar.id}
                          className="media-card"
                          onClick={() => navigate({ page: "artist", provider: ar.provider, id: ar.id })}
                        >
                          {ar.coverUrl ? (
                            <img src={ar.coverUrl} alt="" className="card-art round" loading="lazy" />
                          ) : (
                            <div className="card-art round fallback">
                              <Disc3 size={30} />
                            </div>
                          )}
                          <strong>{ar.name}</strong>
                          <span>Artista</span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {(searchTab === "all" || searchTab === "albums") && searchResult.albums.length > 0 && (
                  <section className="shelf-section">
                    <h2>Álbumes</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.albums.map((al) => (
                        <div
                          key={al.id}
                          className="media-card"
                          onClick={() => navigate({ page: "album", provider: al.provider, id: al.id })}
                        >
                          <div className="card-art-wrap">
                            {al.coverUrl ? (
                              <img src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                            ) : (
                              <div className="card-art fallback">
                                <Disc3 size={30} />
                              </div>
                            )}
                            <button
                              type="button"
                              className="card-play-fab"
                              aria-label={`Reproducir ${al.title}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                void playAlbumCard(al);
                              }}
                            >
                              <Play size={18} fill="currentColor" />
                            </button>
                          </div>
                          <strong>{al.title}</strong>
                          <span>{al.artists.map((a) => a.name).join(", ") || al.releaseDate || "Álbum"}</span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {(searchTab === "all" || searchTab === "playlists") && searchResult.playlists.length > 0 && (
                  <section className="shelf-section">
                    <h2>Playlists</h2>
                    <div className="card-grid mobile-carousel">
                      {searchResult.playlists.map((pl) => (
                        <div
                          key={pl.id}
                          className="media-card"
                          onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
                        >
                          <div className="card-art-wrap">
                            {pl.coverUrl ? (
                              <img src={pl.coverUrl} alt="" className="card-art" loading="lazy" />
                            ) : (
                              <div className="card-art fallback">
                                <ListMusic size={30} />
                              </div>
                            )}
                            <button
                              type="button"
                              className="card-play-fab"
                              aria-label={`Reproducir ${pl.name}`}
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
    const filteredPlaylists = playlists.filter((pl) => {
      if (librarySearch.trim()) {
        return pl.name.toLowerCase().includes(librarySearch.trim().toLowerCase());
      }
      return true;
    });
    const filters: { id: LibraryFilter; label: string }[] = [
      { id: "all", label: "Todo" },
      { id: "playlists", label: "Playlists" },
    ];

    return (
      <div className="view-stack">
        <header className="mobile-section-header">
          <div className="mobile-header-left">
            <MobileAvatarButton />
            <h1>Tu biblioteca</h1>
          </div>
          <div className="mobile-header-actions">
            <button
              type="button"
              className="icon-btn"
              aria-label="Filtrar biblioteca"
              onClick={() => setLibSearchOpen((v) => !v)}
            >
              <Search size={20} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Crear playlist"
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
            placeholder="Filtrar playlists..."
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
          <span className="muted-label">Recientes</span>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label="Alternar vista de lista o cuadrícula"
            onClick={() => setLibraryViewMode(libraryViewMode === "list" ? "grid" : "list")}
          >
            {libraryViewMode === "list" ? <LayoutGrid size={17} /> : <List size={17} />}
          </button>
        </div>

        <div className={libraryViewMode === "grid" ? "library-grid-view" : "library-flat-list"}>
          <button
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "liked" })}
          >
            <span className="spotify-lib-art liked-badge">
              <Heart size={24} fill="currentColor" />
            </span>
            <span className="spotify-lib-meta">
              <strong>Tus Me Gusta</strong>
              <span>
                <Pin size={12} className="pin-accent" />
                {completedCount > 0 && (
                  <span className="downloaded-badge-circle xs" aria-hidden="true">
                    <ArrowDown size={9} strokeWidth={3} />
                  </span>
                )}
                Playlist · {likedTracks.length} canciones
                {completedCount > 0 ? ` · ${completedCount} descargadas` : ""}
              </span>
            </span>
          </button>

          {filteredPlaylists.map((pl) => (
            <button
              key={`${pl.provider}:${pl.id}`}
              type="button"
              className="spotify-lib-item"
              onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
            >
              {pl.coverUrl ? (
                <img src={pl.coverUrl} alt="" className="spotify-lib-art" />
              ) : (
                <span className="spotify-lib-art fallback">
                  <ListMusic size={22} />
                </span>
              )}
              <span className="spotify-lib-meta">
                <strong>{pl.name}</strong>
                <span>
                  Playlist{pl.isLocal ? " · Local" : ""}
                  {pl.trackCount != null ? ` · ${pl.trackCount} canciones` : ""}
                </span>
              </span>
            </button>
          ))}
        </div>
      </div>
    );
  }

  /* ===========================================================
     4. TUS ME GUSTA (Descargas consultables aquí con indicador)
     =========================================================== */
  if (view.page === "liked" || view.page === "downloads") {
    const isSynced = syncedCollections.includes("liked");
    const completedDownloads = downloads.filter((d) => d.status === "completed");
    const downloadedKeys = new Set(completedDownloads.map((d) => d.trackKey));

    // Construir lista de canciones descargadas combinando likedTracks + descargas de playlists/álbumes
    const downloadedTracks: Track[] = [...completedDownloads].map((d) => {
      const existing = likedTracks.find((t) => trackKey(t) === d.trackKey);
      if (existing) return existing;
      return {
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
      };
    });

    const sourceList = likedScope === "downloaded" ? downloadedTracks : likedTracks;
    const filtered = sourceList.filter((t) =>
      `${t.title} ${t.artists.map((a) => a.name).join(" ")}`
        .toLowerCase()
        .includes(filterText.toLowerCase()),
    );
    const likedDownloadedCount = likedTracks.filter((t) => downloadedKeys.has(trackKey(t))).length;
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
          <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero liked">
          <div className="collection-art liked-badge hide-mobile">
            <Heart size={52} fill="currentColor" />
          </div>
          <div className="collection-meta">
            <h1>Tus Me Gusta</h1>
            <p>
              {likedTracks.length} canciones
              {completedDownloads.length > 0
                ? ` · ${completedDownloads.length} descargadas`
                : settings?.autoDownloadLiked
                  ? " · Auto-descarga activa"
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
                  ? `Descargando (${Math.round(likedProgress * 100)}%)`
                  : likedAllDone
                    ? "Descargada offline"
                    : "Descargar Tus Me Gusta"
              }
              onClick={() =>
                void api.toggleCollectionSync("liked", !isSynced, likedTracks).then(async () => {
                  await refreshDownloads();
                  showToast(
                    !isSynced
                      ? "Descargando Tus Me Gusta para uso offline"
                      : "Descarga automática de la colección desactivada",
                  );
                })
              }
            />

            <button
              type="button"
              className="icon-btn"
              title="Aleatorio (Lista actual / Con recomendaciones / Normal)"
              aria-label="Cambiar modo aleatorio en Tus me gusta"
              disabled={filtered.length === 0}
              onClick={() => {
                if (player?.contextUri === "liked" && player?.currentTrack) {
                  void api.cycleShuffle().then((snap) => {
                    setPlayerState(snap);
                    showToast(
                      snap.shuffleMode === "off"
                        ? "Orden normal"
                        : snap.shuffleMode === "smart_shuffle"
                          ? "Aleatorio + Recomendaciones"
                          : "Aleatorio (lista actual)",
                    );
                  });
                } else {
                  const startIdx = Math.floor(Math.random() * filtered.length);
                  void api
                    .playContext(filtered, startIdx, "Tus me gusta", "liked", "classic")
                    .then((snap) => {
                      setPlayerState(snap);
                      showToast("Aleatorio (lista actual)");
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
              placeholder="Buscar en tus canciones..."
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label="Reproducir Tus me gusta"
            disabled={filtered.length === 0}
            onClick={() =>
              void api.playContext(filtered, 0, "Tus me gusta", "liked").then(setPlayerState)
            }
          >
            <Play size={24} fill="currentColor" />
          </button>
        </div>

        <div className="chip-scroll-row liked-filter-row" role="tablist">
          <button
            type="button"
            role="tab"
            className="chip"
            aria-selected={likedScope === "all"}
            onClick={() => setLikedScope("all")}
          >
            Todas ({likedTracks.length})
          </button>
          <button
            type="button"
            role="tab"
            className="chip"
            aria-selected={likedScope === "downloaded"}
            onClick={() => setLikedScope("downloaded")}
          >
            <span className="downloaded-badge-circle xs" aria-hidden="true">
              <ArrowDown size={9} strokeWidth={3} />
            </span>
            Descargadas ({Math.max(completedDownloads.length, likedDownloadedCount)})
          </button>
        </div>

        <TrackList tracks={filtered} contextLabel="Tus me gusta" contextUri="liked" />
      </div>
    );
  }

  /* ===========================================================
     5. PLAYLIST DETAIL
     =========================================================== */
  if (view.page === "playlist") {
    if (detailLoading || !activePlaylist) {
      return <SpotMelLoader label="Cargando playlist..." />;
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
    const filtered = tracks.filter((t) =>
      `${t.title} ${t.artists.map((a) => a.name).join(" ")}`.toLowerCase().includes(filterText.toLowerCase()),
    );

    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <img src={summary.coverUrl} alt={summary.name} className="collection-art" />
          ) : (
            <div className="collection-art fallback">
              <ListMusic size={48} />
            </div>
          )}
          <div className="collection-meta">
            <h1>{summary.name}</h1>
            <p>
              {summary.owner ?? "SpotMel"} · {tracks.length} canciones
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
                  ? `Descargando (${Math.round(plProgress * 100)}%)`
                  : plAllDone
                    ? "Descarga offline activa"
                    : "Descargar playlist"
              }
              onClick={() =>
                void api.toggleCollectionSync(colKey, !isSynced, tracks).then(async () => {
                  await refreshDownloads();
                  showToast(!isSynced ? "Descargando playlist" : "Descarga desactivada");
                })
              }
            />

            <button
              type="button"
              className="icon-btn"
              title="Aleatorio (Lista actual / Con recomendaciones / Normal)"
              aria-label="Cambiar modo aleatorio en playlist"
              disabled={filtered.length === 0}
              onClick={() => {
                if (player?.contextUri === colKey && player?.currentTrack) {
                  void api.cycleShuffle().then((snap) => {
                    setPlayerState(snap);
                    showToast(
                      snap.shuffleMode === "off"
                        ? "Orden normal"
                        : snap.shuffleMode === "smart_shuffle"
                          ? "Aleatorio + Recomendaciones"
                          : "Aleatorio (lista actual)",
                    );
                  });
                } else {
                  const startIdx = Math.floor(Math.random() * filtered.length);
                  void api
                    .playContext(filtered, startIdx, summary.name, colKey, "classic")
                    .then((snap) => {
                      setPlayerState(snap);
                      showToast("Aleatorio (lista actual)");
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
                title="Eliminar playlist"
                onClick={() => {
                  void api.deleteLocalPlaylist(summary.id).then(async () => {
                    await refreshLibrary();
                    navigate({ page: "home" });
                    showToast("Playlist eliminada");
                  });
                }}
              >
                <Trash2 size={19} />
              </button>
            )}

            <input
              type="search"
              className="inline-filter"
              placeholder="Filtrar en playlist..."
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </div>

          <button
            type="button"
            className="spotify-play-circle"
            aria-label="Reproducir playlist"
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
      return <SpotMelLoader label="Cargando álbum..." />;
    }
    const { summary, tracks } = activeAlbum;
    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <img src={summary.coverUrl} alt={summary.title} className="collection-art" />
          ) : (
            <div className="collection-art fallback">
              <Disc3 size={48} />
            </div>
          )}
          <div className="collection-meta">
            <h1>{summary.title}</h1>
            <p>
              {summary.artists.map((a) => a.name).join(", ")} · {tracks.length} pistas
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <button
              type="button"
              className="download-circle-btn"
              title="Descargar álbum"
              aria-label="Descargar álbum"
              onClick={() =>
                void api.downloadTracks(tracks).then(() => showToast("Descargando álbum"))
              }
            >
              <ArrowDown size={20} />
            </button>
          </div>
          <button
            type="button"
            className="spotify-play-circle"
            aria-label="Reproducir álbum"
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
      return <SpotMelLoader label="Cargando artista..." />;
    }
    const { summary, topTracks, albums } = activeArtist;
    return (
      <div className="view-stack">
        <div className="mobile-subpage-bar">
          <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
            <ChevronLeft size={22} />
          </button>
        </div>

        <header className="collection-hero">
          {summary.coverUrl ? (
            <img src={summary.coverUrl} alt={summary.name} className="collection-art round" />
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
            <h2>Populares</h2>
            <TrackList
              tracks={topTracks}
              contextLabel={summary.name}
              contextUri={`artist:${summary.id}`}
            />
          </section>
        )}

        {albums.length > 0 && (
          <section className="shelf-section">
            <h2>Discografía</h2>
            <div className="card-grid mobile-carousel">
              {albums.map((al) => (
                <div
                  key={al.id}
                  className="media-card"
                  onClick={() => navigate({ page: "album", provider: al.provider, id: al.id })}
                >
                  {al.coverUrl ? (
                    <img src={al.coverUrl} alt="" className="card-art" loading="lazy" />
                  ) : (
                    <div className="card-art fallback">
                      <Disc3 size={30} />
                    </div>
                  )}
                  <strong>{al.title}</strong>
                  <span>{al.releaseDate ?? "Álbum"}</span>
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
    );
  }

  /* ===========================================================
     7. LETRAS
     =========================================================== */
  const activeIdx = activeLyricIdx;
  return (
    <div
      className="lyrics-cinema"
      onTouchStart={() => {
        manualLyricScrollUntilRef.current = performance.now() + 4000;
      }}
      onWheel={() => {
        manualLyricScrollUntilRef.current = performance.now() + 4000;
      }}
    >
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>Letra</h1>
      </div>
      <div className="lyrics-cinema-header">
        <Mic2 size={20} />
        <div>
          <h2>{currentTrack?.title ?? "Sin canción activa"}</h2>
          <p>{currentTrack?.artists.map((a) => a.name).join(", ") ?? "Reproduce música para ver la letra"}</p>
        </div>
      </div>
      {!currentTrack ? (
        <p className="muted-text">Reproduce una canción para cargar letras sincronizadas.</p>
      ) : lyricsLoading ? (
        <div className="loading-row">
          <div className="spinner-xs" /> Buscando letra sincronizada...
        </div>
      ) : lyrics?.lines?.length ? (
        <div className="lyrics-lines">
          {lyrics.lines.map((line, idx) => {
            const isActive = idx === activeIdx;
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
                {line.text || "♪"}
              </button>
            );
          })}
        </div>
      ) : (
        <pre className="lyrics-plain">{lyrics?.plain ?? "No se encontró letra para esta canción."}</pre>
      )}
    </div>
  );
}
