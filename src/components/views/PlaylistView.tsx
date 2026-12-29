import { CoverImage } from "../CoverImage";
import { useState } from "react";
import { ChevronLeft, Heart, ListMusic, Play, Plus, Shuffle, Sparkles, Trash2 } from "lucide-react";
import { api, stripAccentsLower, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { TrackList } from "../TrackList";
import { SpotMelLoader, DownloadRingButton } from "./shared";

export function PlaylistView() {
  const { t } = useT();
  const { goBack, downloads, syncedCollections, activePlaylist, detailLoading, player, navigate, setPlayerState, refreshDownloads, refreshLibrary, showToast } = useSpotMelStore();
  const [filterText, setFilterText] = useState("");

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
