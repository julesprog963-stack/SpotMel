import { CoverImage } from "../CoverImage";
import { useEffect, useState, type FormEvent } from "react";
import { Disc3, ListMusic, Play, Search, X } from "lucide-react";
import { api } from "../../api";
import { getBrowseCategories } from "../../i18n";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { PIXEL_SCENE_ASSETS } from "../hardware/PixelArtBackdrop";
import { TrackList } from "../TrackList";
import { SpotMelLoader, MobileAvatarButton, useViewActions } from "./shared";

export function SearchView() {
  const { t, language } = useT();
  const { searchQuery, runSearch, recentSearches, searchResult, searchLoading, settings, navigate, switchProvider } = useSpotMelStore();
  const { playAlbumCard, playPlaylistCard } = useViewActions();
  const browseCategories = getBrowseCategories(language);
  const [searchTab, setSearchTab] = useState<"all" | "tracks" | "albums" | "artists" | "playlists">("all");
  const [searchInput, setSearchInput] = useState(searchQuery);
  useEffect(() => {
    setSearchInput(searchQuery);
  }, [searchQuery]);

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
