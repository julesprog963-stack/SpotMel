import { useState } from "react";
import { ChevronLeft, Heart, Play, Shuffle, Sparkles } from "lucide-react";
import { api, stripAccentsLower, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { TrackList } from "../TrackList";
import { DownloadRingButton } from "./shared";

export function LikedView() {
  const { t } = useT();
  const { goBack, likedTracks, downloads, syncedCollections, settings, player, setPlayerState, refreshDownloads, showToast } = useSpotMelStore();
  const [filterText, setFilterText] = useState("");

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
