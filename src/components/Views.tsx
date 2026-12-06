import { useEffect, useState, type DragEvent, type FormEvent } from "react";
import {
  CheckCircle2,
  ChevronLeft,
  CloudOff,
  Disc3,
  Download,
  FileMusic,
  FolderPlus,
  Heart,
  LayoutGrid,
  List,
  ListMusic,
  Mic2,
  Palette,
  Pause,
  Pin,
  Play,
  Plus,
  RefreshCw,
  Search,
  Shuffle,
  Trash2,
  X,
} from "lucide-react";
import { api, formatBytes, formatDuration, trackKey } from "../api";
import { useSpotMelStore, type LibraryFilter } from "../store/useSpotMelStore";
import type { AlbumSummary, PlaylistSummary, Track } from "../types";
import { TrackList } from "./TrackList";
import { SettingsView } from "./SettingsView";

const BROWSE_CATEGORIES = [
  { label: "Pop Hits", query: "pop hits", bg: "linear-gradient(135deg, #2563eb, #1e3a8a)" },
  { label: "Regional Mexicano", query: "regional mexicano corridos", bg: "linear-gradient(135deg, #0d9488, #115e59)" },
  { label: "Urbano y Reggaetón", query: "reggaeton urbano latino", bg: "linear-gradient(135deg, #db2777, #831843)" },
  { label: "Indie en Español", query: "indie rock en espanol", bg: "linear-gradient(135deg, #7c3aed, #4c1d95)" },
  { label: "Rock Clásico", query: "rock en espanol clasicos", bg: "linear-gradient(135deg, #d97706, #78350f)" },
  { label: "Electrónica", query: "electronic dance hits", bg: "linear-gradient(135deg, #0284c7, #0c4a6e)" },
  { label: "Hip-Hop & Rap", query: "hip hop rap", bg: "linear-gradient(135deg, #dc2626, #7f1d1d)" },
  { label: "Románticas", query: "baladas romanticas", bg: "linear-gradient(135deg, #be185d, #4c0519)" },
];

function MobileAvatarButton() {
  const { settings, setMobileDrawerOpen } = useSpotMelStore();
  const initial = (settings?.spotifyUserName || "S").slice(0, 1).toUpperCase();
  return (
    <button
      type="button"
      className="mobile-avatar-btn"
      aria-label="Abrir menú de perfil y estilos"
      onClick={() => setMobileDrawerOpen(true)}
    >
      {initial}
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
    localTracks,
    activePlaylist,
    activeAlbum,
    activeArtist,
    detailLoading,
    settings,
    switchProvider,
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
    themeStyle,
    toggleThemeStyle,
    showToast,
  } = useSpotMelStore();

  const view = history[historyIndex] ?? { page: "home" };
  const [homeChip, setHomeChip] = useState<"all" | "music">("all");
  const [searchTab, setSearchTab] = useState<"all" | "tracks" | "albums" | "artists" | "playlists">("all");
  const [searchInput, setSearchInput] = useState(searchQuery);
  const [filterText, setFilterText] = useState("");
  const [libSearchOpen, setLibSearchOpen] = useState(false);
  const [lyrics, setLyrics] = useState<{ synced: boolean; lines: { timeMs: number | null; text: string }[]; plain: string | null } | null>(null);
  const [scanningLocal, setScanningLocal] = useState(false);

  const currentTrack = player?.currentTrack ?? null;
  const provider = settings?.metadataProvider ?? "ytmusic";

  useEffect(() => {
    setFilterText("");
  }, [view.page, "id" in view ? view.id : ""]);

  useEffect(() => {
    setSearchInput(searchQuery);
  }, [searchQuery]);

  useEffect(() => {
    if (view.page !== "lyrics" || !currentTrack) return;
    let cancelled = false;
    api
      .getLyrics(currentTrack)
      .then((res) => {
        if (!cancelled) setLyrics(res);
      })
      .catch(() => {
        if (!cancelled) setLyrics(null);
      });
    return () => {
      cancelled = true;
    };
  }, [view.page, currentTrack ? trackKey(currentTrack) : null]);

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
      return true;
    });

    return (
      <div className="view-stack home-view">
        {/* Mobile Spotify-style header: Avatar + Pills */}
        <header className="mobile-home-header">
          <MobileAvatarButton />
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
              className="chip"
              onClick={() => {
                if (provider === "ytmusic" && !settings?.spotifyLoggedIn) {
                  showToast("Conecta Spotify en Configuración");
                  navigate({ page: "settings" });
                } else {
                  void switchProvider(provider === "ytmusic" ? "spotify" : "ytmusic");
                }
              }}
            >
              {provider === "spotify" ? "Spotify" : "YT Music"}
            </button>
            <button
              type="button"
              className="chip"
              onClick={() => void toggleThemeStyle()}
            >
              <span className="theme-dot" data-style={themeStyle} aria-hidden="true" />
              {themeStyle === "blue" ? "Azul" : "Rosa"}
            </button>
          </div>
        </header>

        {/* Desktop greeting header */}
        <section className="hero-banner hide-mobile">
          <div>
            <h1>Buenas tardes</h1>
            <p className="muted-text">
              Catálogo {provider === "spotify" ? "Spotify Web API" : "YouTube Music"} · Audio YouTube
            </p>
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

        {/* 2-Column Quick Access Grid (Spotify mobile style) */}
        <section className="quick-grid" aria-label="Accesos rápidos">
          <button type="button" className="quick-tile" onClick={() => navigate({ page: "liked" })}>
            <span className="quick-art liked-badge">
              <Heart size={19} fill="currentColor" />
            </span>
            <strong>Tus me gusta</strong>
          </button>
          <button type="button" className="quick-tile" onClick={() => navigate({ page: "downloads" })}>
            <span className="quick-art offline-badge">
              <Download size={19} />
            </span>
            <strong>Descargas offline</strong>
          </button>
          {playlists.slice(0, 6).map((pl) => (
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

        {settings?.offlineMode && (
          <div className="offline-notice">
            <CloudOff size={18} />
            <div>
              <strong>Modo sin conexión activo</strong>
              <p>Escuchando solo música guardada en el dispositivo.</p>
            </div>
            <button
              type="button"
              className="secondary-btn"
              onClick={() => navigate({ page: "downloads" })}
            >
              Abrir descargas
            </button>
          </div>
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
     2. BUSCAR (Spotify white search box + Explore genre tiles)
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

        {/* Crisp white search pill matching Spotify Android */}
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
                    style={{ background: cat.bg }}
                    onClick={() => {
                      setSearchInput(cat.query);
                      void runSearch(cat.query);
                    }}
                  >
                    <strong>{cat.label}</strong>
                    <span className="explore-disc" aria-hidden="true">
                      <Disc3 size={34} />
                    </span>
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
              <div className="dialog-loading">
                <span className="spinner-xs" /> Buscando música...
              </div>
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
     3. TU BIBLIOTECA (Spotify flat list + grid view toggle)
     =========================================================== */
  if (view.page === "library") {
    const completedDownloads = downloads.filter((d) => d.status === "completed").length;
    const filteredPlaylists = playlists.filter((pl) => {
      if (libraryFilter === "local" && !pl.isLocal) return false;
      if (libraryFilter === "offline") return false;
      if (librarySearch.trim()) {
        return pl.name.toLowerCase().includes(librarySearch.trim().toLowerCase());
      }
      return true;
    });
    const filters: { id: LibraryFilter; label: string }[] = [
      { id: "all", label: "Todo" },
      { id: "playlists", label: "Playlists" },
      { id: "offline", label: "Offline" },
      { id: "local", label: "Locales" },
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
                <Pin size={12} className="pin-accent" /> Playlist · {likedTracks.length} canciones
              </span>
            </span>
          </button>

          <button
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "downloads" })}
          >
            <span className="spotify-lib-art offline-badge">
              <Download size={22} />
            </span>
            <span className="spotify-lib-meta">
              <strong>Descargas offline</strong>
              <span>
                <Pin size={12} className="pin-accent" /> {completedDownloads} listas sin conexión
              </span>
            </span>
          </button>

          <button
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "localFiles" })}
          >
            <span className="spotify-lib-art local-badge">
              <FileMusic size={22} />
            </span>
            <span className="spotify-lib-meta">
              <strong>Archivos locales</strong>
              <span>{localTracks.length} pistas en tu teléfono</span>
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
                  Playlist · {pl.isLocal ? "Local" : pl.provider === "spotify" ? "Spotify" : "YTM"}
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
     4. TUS ME GUSTA (Matches Spotify #6)
     =========================================================== */
  if (view.page === "liked") {
    const isSynced = syncedCollections.includes("liked");
    const filtered = likedTracks.filter((t) =>
      `${t.title} ${t.artists.map((a) => a.name).join(" ")}`.toLowerCase().includes(filterText.toLowerCase()),
    );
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
              {likedTracks.length} canciones ·{" "}
              {settings?.autoDownloadLiked ? "Auto-descarga activa" : "Sin auto-descarga"}
            </p>
          </div>
        </header>

        <div className="collection-action-bar">
          <div className="collection-action-left">
            <button
              type="button"
              className="icon-btn"
              aria-pressed={isSynced}
              title={isSynced ? "Sincronizada offline" : "Descargar para offline"}
              onClick={() =>
                void api.toggleCollectionSync("liked", !isSynced, likedTracks).then(async () => {
                  await refreshDownloads();
                  showToast(
                    !isSynced
                      ? "Tus me gusta se están descargando offline"
                      : "Sincronización offline desactivada",
                  );
                })
              }
            >
              {isSynced ? <CheckCircle2 size={20} className="accent-text" /> : <Download size={20} />}
            </button>

            <button
              type="button"
              className="icon-btn"
              title="Smart Shuffle"
              aria-label="Reproducir en Smart Shuffle"
              disabled={filtered.length === 0}
              onClick={() =>
                void api
                  .playContext(filtered, 0, "Tus me gusta", "liked", "smart_shuffle")
                  .then(setPlayerState)
              }
            >
              <Shuffle size={20} className={player?.shuffleMode !== "off" ? "accent-text" : ""} />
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

        <TrackList tracks={filtered} contextLabel="Tus me gusta" contextUri="liked" />
      </div>
    );
  }

  /* ===========================================================
     5. PLAYLIST DETAIL
     =========================================================== */
  if (view.page === "playlist") {
    if (detailLoading || !activePlaylist) {
      return (
        <div className="dialog-loading">
          <span className="spinner-xs" /> Cargando playlist...
        </div>
      );
    }
    const { summary, tracks } = activePlaylist;
    const colKey = `playlist:${summary.provider}:${summary.id}`;
    const isSynced = syncedCollections.includes(colKey);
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
            <button
              type="button"
              className="icon-btn"
              title={isSynced ? "Offline activo" : "Descargar playlist"}
              onClick={() =>
                void api.toggleCollectionSync(colKey, !isSynced, tracks).then(async () => {
                  await refreshDownloads();
                  showToast(!isSynced ? "Playlist en descarga offline" : "Descarga desactivada");
                })
              }
            >
              {isSynced ? <CheckCircle2 size={20} className="accent-text" /> : <Download size={20} />}
            </button>

            <button
              type="button"
              className="icon-btn"
              title="Aleatorio"
              disabled={filtered.length === 0}
              onClick={() =>
                void api.playContext(filtered, 0, summary.name, colKey, "fewer_repeats").then(setPlayerState)
              }
            >
              <Shuffle size={20} />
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
      return (
        <div className="dialog-loading">
          <span className="spinner-xs" /> Cargando álbum...
        </div>
      );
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
              className="pill-btn"
              onClick={() =>
                void api.downloadTracks(tracks).then(() => showToast("Descargando álbum completo"))
              }
            >
              <Download size={15} /> Descargar todo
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
      return (
        <div className="dialog-loading">
          <span className="spinner-xs" /> Cargando artista...
        </div>
      );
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
     7. LETRAS, DESCARGAS & LOCALES
     =========================================================== */
  if (view.page === "lyrics") {
    const posMs = player?.positionMs ?? 0;
    let activeIdx = -1;
    if (lyrics?.synced && lyrics.lines.length) {
      for (let i = 0; i < lyrics.lines.length; i++) {
        const tm = lyrics.lines[i].timeMs;
        if (tm !== null && tm <= posMs + 150) activeIdx = i;
      }
    }
    return (
      <div className="lyrics-cinema">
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
        ) : lyrics?.lines?.length ? (
          <div className="lyrics-lines">
            {lyrics.lines.map((line, idx) => (
              <button
                key={idx}
                type="button"
                className="lyric-line"
                data-active={idx === activeIdx}
                onClick={() => {
                  if (line.timeMs !== null) {
                    void api.seekTrack(line.timeMs).then(setPlayerState);
                  }
                }}
              >
                {line.text || "♪"}
              </button>
            ))}
          </div>
        ) : (
          <pre className="lyrics-plain">{lyrics?.plain ?? "No se encontró letra para esta canción."}</pre>
        )}
      </div>
    );
  }

  if (view.page === "downloads") {
    const readyEntries = downloads.filter((d) => d.status === "completed");
    const offlineTracks: Track[] = readyEntries.map((d) => ({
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
    }));

    return (
      <div className="view-stack">
        <div className="mobile-section-header">
          <div className="mobile-header-left">
            <MobileAvatarButton />
            <h1>Descargas ({readyEntries.length})</h1>
          </div>
          <button
            type="button"
            className="spotify-play-circle sm"
            disabled={offlineTracks.length === 0}
            aria-label="Reproducir descargas offline"
            onClick={() =>
              void api.playContext(offlineTracks, 0, "Descargas offline", "downloads").then(setPlayerState)
            }
          >
            <Play size={19} fill="currentColor" />
          </button>
        </div>

        <div className="view-header-row hide-mobile">
          <h1>Descargas ({readyEntries.length} listas)</h1>
          <button
            type="button"
            className="primary-btn"
            disabled={offlineTracks.length === 0}
            onClick={() =>
              void api.playContext(offlineTracks, 0, "Descargas offline", "downloads").then(setPlayerState)
            }
          >
            <Play size={16} fill="currentColor" /> Reproducir offline
          </button>
        </div>

        {downloads.length === 0 ? (
          <div className="empty-state">
            <p>Todavía no has descargado canciones. Pulsa Descargar en cualquier pista o activa Auto-descarga de Me gusta.</p>
          </div>
        ) : (
          <div className="download-table">
            {downloads.map((d) => (
              <div key={d.trackKey} className="download-row">
                {d.coverUrl ? (
                  <img src={d.coverUrl} alt="" className="queue-thumb" />
                ) : (
                  <span className="queue-thumb fallback">
                    <Disc3 size={16} />
                  </span>
                )}
                <div className="download-meta">
                  <strong>{d.title}</strong>
                  <span>
                    {d.artist} · {formatDuration(d.durationMs)}
                    {d.fileSize > 0 ? ` · ${formatBytes(d.fileSize)}` : ""}
                  </span>
                </div>
                <span className={`status-pill ${d.status}`}>
                  {d.status === "completed"
                    ? "Lista offline"
                    : d.status === "downloading"
                      ? `${Math.round(d.progress * 100)}%`
                      : d.status === "waiting"
                        ? "En cola"
                        : "Error"}
                </span>
                {d.status === "completed" && (
                  <button
                    type="button"
                    className="icon-btn-sm"
                    title="Reproducir archivo local"
                    onClick={() => {
                      const matched = offlineTracks.find((t) => trackKey(t) === d.trackKey);
                      if (matched) {
                        void api.playContext([matched], 0, "Descargas offline").then(setPlayerState);
                      }
                    }}
                  >
                    {currentTrack && trackKey(currentTrack) === d.trackKey && player?.status === "playing" ? (
                      <Pause size={15} />
                    ) : (
                      <Play size={15} />
                    )}
                  </button>
                )}
                <button
                  type="button"
                  className="icon-btn-sm"
                  aria-label={`Eliminar descarga ${d.title}`}
                  onClick={() =>
                    void api.deleteDownload(d.trackKey).then(() => {
                      void refreshDownloads();
                      showToast("Archivo eliminado");
                    })
                  }
                >
                  <Trash2 size={15} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    );
  }

  // localFiles
  const handleAddLocalFolder = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const picked = await open({ directory: true, multiple: false, title: "Selecciona carpeta de música" });
      if (typeof picked === "string" && picked) {
        const currentDirs = settings?.localMusicDirs ?? [];
        if (!currentDirs.includes(picked)) {
          const updated = await api.updateSettings({ localMusicDirs: [...currentDirs, picked] });
          useSpotMelStore.setState({ settings: updated });
        }
        setScanningLocal(true);
        const found = await api.scanLocalFiles();
        useSpotMelStore.setState({ localTracks: found });
        setScanningLocal(false);
        showToast(`Escaneo completo: ${found.length} canciones locales`);
      }
    } catch (e) {
      setScanningLocal(false);
      showToast(`Añade rutas en Configuración: ${String(e)}`);
    }
  };

  return (
    <div className="view-stack">
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>Archivos locales ({localTracks.length})</h1>
      </div>

      <div className="view-header-row hide-mobile">
        <h1>Archivos locales ({localTracks.length})</h1>
      </div>

      <div className="collection-toolbar">
        <button type="button" className="secondary-btn" onClick={() => void handleAddLocalFolder()}>
          <FolderPlus size={16} /> Añadir carpeta
        </button>
        <button
          type="button"
          className="primary-btn"
          disabled={scanningLocal}
          onClick={async () => {
            setScanningLocal(true);
            try {
              const tracks = await api.scanLocalFiles();
              useSpotMelStore.setState({ localTracks: tracks });
              showToast(`${tracks.length} pistas locales detectadas`);
            } finally {
              setScanningLocal(false);
            }
          }}
        >
          <RefreshCw size={15} className={scanningLocal ? "spin" : ""} /> Re-escanear
        </button>
      </div>
      <TrackList tracks={localTracks} contextLabel="Archivos locales" contextUri="local" />
    </div>
  );
}
