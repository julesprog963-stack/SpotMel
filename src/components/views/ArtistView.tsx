import { CoverImage } from "../CoverImage";
import { ChevronLeft, Disc3 } from "lucide-react";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { TrackList } from "../TrackList";
import { SpotMelLoader } from "./shared";

export function ArtistView() {
  const { t } = useT();
  const { goBack, activeArtist, detailLoading, navigate } = useSpotMelStore();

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
