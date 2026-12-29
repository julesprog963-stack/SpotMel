import type { DragEvent } from "react";
import { ArrowDown, CheckCircle2 } from "lucide-react";
import { api } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { AlbumSummary, PlaylistSummary, Track } from "../../types";
import { SpotMelSignature } from "../SplashScreen";

export function SpotMelLoader({ label }: { label: string }) {
  return (
    <div className="spotmel-loader" role="status" aria-live="polite">
      <div className="spotmel-loader-ring">
        <SpotMelSignature className="spotmel-loader-signature" />
      </div>
      <p className="spotmel-loader-text">{label}</p>
    </div>
  );
}


export function DownloadRingButton({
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


export function MobileAvatarButton() {
  const { t } = useT();
  const { settings, setMobileDrawerOpen } = useSpotMelStore();
  const displayName = settings?.localUserName || settings?.spotifyUserName || "SpotMel";
  const initial = displayName.slice(0, 1).toUpperCase();
  const avatarUrl = settings?.localUserAvatar || settings?.spotifyUserImage || null;
  return (
    <button
      type="button"
      className="mobile-avatar-btn"
      aria-label={t("app.drawer.aria")}
      onClick={() => setMobileDrawerOpen(true)}
    >
      {avatarUrl ? (
        <img src={avatarUrl} alt={displayName} className="mobile-avatar-img" />
      ) : (
        initial
      )}
    </button>
  );
}


export function useViewActions() {
  const { setDragPayload, setPlayerState, showToast } = useSpotMelStore();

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
        const snap = await api.playContext(
          detail.tracks,
          0,
          album.title,
          `album:${album.provider}:${album.id}`,
        );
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
        const snap = await api.playContext(
          detail.tracks,
          0,
          pl.name,
          `playlist:${pl.provider}:${pl.id}`,
        );
        setPlayerState(snap);
      }
    } catch (e) {
      showToast(String(e));
    }
  };

  return { handleDragTracks, playAlbumCard, playPlaylistCard };
}
