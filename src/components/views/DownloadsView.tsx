import { useState } from "react";
import { ArrowDown, ChevronLeft, Play, Shuffle } from "lucide-react";
import { api, stripAccentsLower, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { Track } from "../../types";
import { TrackList } from "../TrackList";

export function DownloadsView() {
  const { t } = useT();
  const { goBack, likedTracks, downloads, localTracks, player, setPlayerState, showToast } = useSpotMelStore();
  const [filterText, setFilterText] = useState("");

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
