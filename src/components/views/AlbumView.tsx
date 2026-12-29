import { CoverImage } from "../CoverImage";
import { ArrowDown, ChevronLeft, Disc3, Play } from "lucide-react";
import { api } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { TrackList } from "../TrackList";
import { SpotMelLoader } from "./shared";

export function AlbumView() {
  const { t } = useT();
  const { goBack, activeAlbum, detailLoading, setPlayerState, showToast } = useSpotMelStore();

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
