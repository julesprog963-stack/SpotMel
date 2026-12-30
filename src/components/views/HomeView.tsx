import { CoverImage } from "../CoverImage";
import { useState } from "react";
import { CloudOff, Disc3, Heart, ListMusic, Play, RefreshCw, Sparkles } from "lucide-react";
import { api } from "../../api";
import { getTimeGreeting } from "../../i18n";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { TrackList } from "../TrackList";
import { RadioMataloCard } from "./RadioMataloCard";
import { MobileAvatarButton, useViewActions } from "./shared";

export function HomeView() {
  const { t, language } = useT();
  const { homeSections, homeLoading, refreshHome, playlists, downloads, settings, navigate, setPlayerState, setSceneDrawerOpen, networkOffline } = useSpotMelStore();
  const { handleDragTracks, playAlbumCard, playPlaylistCard } = useViewActions();
  const [homeChip, setHomeChip] = useState<"all" | "music" | "playlists">("all");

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

      {homeChip !== "playlists" && <RadioMataloCard />}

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
