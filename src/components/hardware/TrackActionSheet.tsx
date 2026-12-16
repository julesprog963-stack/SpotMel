import { createPortal } from "react-dom";
import {
  Disc3,
  Download,
  ExternalLink,
  ListMusic,
  Share2,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  User,
  X,
} from "lucide-react";
import { api, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { Track } from "../../types";

export interface TrackActionSheetProps {
  track: Track;
  open: boolean;
  onClose: () => void;
  onSourcePicker?: () => void;
  onOpenQueue?: () => void;
  onDismissPlayer?: (after?: () => void) => void;
}

/**
 * Shared quick-action bottom sheet for the active track in both the
 * Modern player view (`SpotifyNowPlaying`) and the Retro MP3 shell (`HardwareChassis`).
 */
export function TrackActionSheet({
  track,
  open,
  onClose,
  onSourcePicker,
  onOpenQueue,
  onDismissPlayer,
}: TrackActionSheetProps) {
  const { t } = useT();
  const {
    downloads,
    refreshDownloads,
    setAddToPlaylistTrack,
    setShareTrack,
    navigate,
    showToast,
  } = useSpotMelStore();

  if (!open) return null;

  const tKey = trackKey(track);
  const dl = downloads.find((d) => d.trackKey === tKey);
  const isDownloaded = dl?.status === "completed";
  const isDownloading = dl?.status === "downloading" || dl?.status === "waiting";
  const dlPct = Math.max(0, Math.min(99, Math.round((dl?.progress ?? 0) * 100)));
  const isLocalTrack = track.provider === "local";

  const dismissAndRun = (fn: () => void) => {
    onClose();
    if (onDismissPlayer) {
      onDismissPlayer(fn);
    } else {
      fn();
    }
  };

  return createPortal(
    <div
      className="track-sheet-backdrop"
      role="presentation"
      onClick={onClose}
    >
      <div
        className="track-action-sheet"
        role="dialog"
        aria-label={t("tracks.optionsFor", { title: track.title })}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="track-sheet-head">
          {track.coverUrl ? (
            <img src={track.coverUrl} alt="" className="track-sheet-cover" />
          ) : (
            <span className="track-sheet-cover fallback">
              <Disc3 size={20} />
            </span>
          )}
          <div className="track-sheet-meta">
            <strong>{track.title}</strong>
            <span>
              {track.artists.map((a) => a.name).join(", ") || t("hw.unknownArtist")}
            </span>
          </div>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("tracks.closeMenu")}
            onClick={onClose}
          >
            <X size={18} />
          </button>
        </div>

        <div className="track-sheet-actions" role="menu">
          {onOpenQueue && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onClose();
                onOpenQueue();
              }}
            >
              <ListMusic size={18} /> {t("hw.openQueue")}
            </button>
          )}

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onClose();
              setAddToPlaylistTrack(track);
            }}
          >
            <Sparkles size={18} /> {t("tracks.addToPlaylist")}
          </button>

          {!isLocalTrack &&
            (isDownloaded ? (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onClose();
                  void api.deleteDownload(tKey).then(() => {
                    void refreshDownloads();
                    showToast(t("tracks.downloadRemoved", { title: track.title }));
                  });
                }}
              >
                <Trash2 size={18} /> {t("tracks.removeDownload")}
              </button>
            ) : isDownloading ? (
              <button type="button" role="menuitem" disabled>
                <Download size={18} /> {t("tracks.downloadingPct", { pct: dlPct })}
              </button>
            ) : (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onClose();
                  void api.downloadTracks([track]).then(() => {
                    showToast(t("tracks.downloadingTrack", { title: track.title }));
                  });
                }}
              >
                <Download size={18} /> {t("tracks.downloadOffline")}
              </button>
            ))}

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onClose();
              setShareTrack(track);
            }}
          >
            <Share2 size={18} /> {t("tracks.shareTrack")}
          </button>

          {!isLocalTrack && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onClose();
                showToast(t("ext.openingSpotify"));
                void api.openTrackInSpotify(track).catch(() => {
                  showToast(t("ext.spotifyErr"));
                });
              }}
            >
              <ExternalLink size={18} /> {t("tracks.openInSpotify")}
            </button>
          )}

          {!isLocalTrack && onSourcePicker && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onClose();
                onSourcePicker();
              }}
            >
              <SlidersHorizontal size={18} /> {t("tracks.changeSource")}
            </button>
          )}

          {!isLocalTrack && track.album?.id && (
            <button
              type="button"
              role="menuitem"
              onClick={() =>
                dismissAndRun(() =>
                  navigate({
                    page: "album",
                    provider: track.provider,
                    id: track.album!.id,
                  }),
                )
              }
            >
              <Disc3 size={18} /> {t("tracks.goToAlbum")}
            </button>
          )}

          {!isLocalTrack && (track.artists[0]?.id || track.artists[0]?.name) && (
            <button
              type="button"
              role="menuitem"
              onClick={() =>
                dismissAndRun(() =>
                  navigate({
                    page: "artist",
                    provider: track.provider,
                    id: track.artists[0].id || track.artists[0].name,
                  }),
                )
              }
            >
              <User size={18} /> {t("tracks.goToArtist")}
            </button>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}
