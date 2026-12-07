import { useEffect, useRef, useState } from "react";
import { Disc3, Repeat, Repeat1, Shuffle, Sparkles } from "lucide-react";
import { formatDuration } from "../../api";
import type { Mp3SkinId, RepeatMode, ShuffleMode, Track } from "../../types";

interface OledDisplayProps {
  track: Track;
  skin: Mp3SkinId;
  isPlaying: boolean;
  isLoading: boolean;
  posMs: number;
  durMs: number;
  shuffleMode: ShuffleMode;
  repeatMode: RepeatMode;
  queueIndex: number;
  queueTotal: number;
  contextLabel?: string | null;
  onSeek: (ms: number) => void;
}

export function OledDisplay({
  track,
  skin,
  isPlaying,
  isLoading,
  posMs,
  durMs,
  shuffleMode,
  repeatMode,
  queueIndex,
  queueTotal,
  contextLabel,
  onSeek,
}: OledDisplayProps) {
  const safeDur = Math.max(durMs, 1);
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const [holdPosMs, setHoldPosMs] = useState<number | null>(null);
  const holdTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setScrubMs(null);
    setHoldPosMs(null);
  }, [track.id]);

  const effectivePos = scrubMs ?? holdPosMs ?? posMs;
  const clampedPos = Math.min(Math.max(0, effectivePos), safeDur);
  const progressPct = Math.min(100, Math.max(0, (clampedPos / safeDur) * 100));
  const remainingMs = Math.max(0, safeDur - clampedPos);
  const trackCounter =
    queueTotal > 0
      ? `${String(queueIndex).padStart(2, "0")} / ${String(queueTotal).padStart(2, "0")}`
      : "01 / 01";

  const commitSeek = (targetMs: number) => {
    setScrubMs(null);
    setHoldPosMs(targetMs);
    if (holdTimerRef.current !== null) window.clearTimeout(holdTimerRef.current);
    holdTimerRef.current = window.setTimeout(() => {
      setHoldPosMs(null);
    }, 700);
    onSeek(targetMs);
  };

  return (
    <div className="oled-bezel" data-skin={skin}>
      <div className="oled-screen">
        {/* Hardware status strip */}
        <div className="oled-status-bar">
          <span className="oled-status-left">
            <span className="oled-led-dot" data-playing={isPlaying} data-loading={isLoading} />
            <span>{isLoading ? "CARGANDO" : isPlaying ? "REPRODUCIENDO AHORA" : "EN PAUSA"}</span>
          </span>
          <span className="oled-status-icons">
            {shuffleMode !== "off" && (
              <span className="oled-status-pill" title="Aleatorio">
                {shuffleMode === "smart_shuffle" ? <Sparkles size={11} /> : <Shuffle size={11} />}
              </span>
            )}
            {repeatMode !== "off" && (
              <span className="oled-status-pill" title="Repetir">
                {repeatMode === "track" ? <Repeat1 size={11} /> : <Repeat size={11} />}
              </span>
            )}
          </span>
        </div>

        {/* Minimal/Modern skin uses large centered hero artwork; classic/hardware skins use side-by-side 3D cover */}
        <div className="oled-body" data-layout={skin === "minimal" ? "hero" : "classic"}>
          <div className="oled-cover-stage" data-playing={isPlaying}>
            <div className="oled-cover-tilt">
              {track.coverUrl ? (
                <img src={track.coverUrl} alt={track.title} className="oled-cover-img" />
              ) : (
                <div className="oled-cover-img fallback">
                  <Disc3 size={42} />
                </div>
              )}
              <div className="oled-cover-glint" aria-hidden="true" />
            </div>
            {track.coverUrl && skin !== "minimal" && (
              <img
                src={track.coverUrl}
                alt=""
                aria-hidden="true"
                className="oled-cover-reflection"
              />
            )}
          </div>

          <div className="oled-meta-col">
            <h2 className="oled-track-title">{track.title}</h2>
            <p className="oled-track-artist">
              {track.artists.map((a) => a.name).join(", ") || "Artista desconocido"}
            </p>
            <p className="oled-track-album">
              {track.album?.name || contextLabel || "SpotMel"}
            </p>

            <div className="oled-tech-row">
              <span className="oled-counter tabular-num">{trackCounter}</span>
              <span className="oled-pixel-eq" data-playing={isPlaying} aria-hidden="true">
                <i />
                <i />
                <i />
                <i />
                <i />
              </span>
            </div>
          </div>
        </div>

        {/* Cassette twin spinning reels strip for Tape Deck 84 skin */}
        {skin === "cassette" && (
          <div className="cassette-window" data-playing={isPlaying} aria-hidden="true">
            <span className="cassette-reel" />
            <span className="cassette-bridge">C-90 · METAL</span>
            <span className="cassette-reel" />
          </div>
        )}

        {/* Smooth tactile scrubber with visible glowing thumb dot */}
        <div className="oled-scrubber-wrap" data-scrubbing={scrubMs !== null}>
          <div className="oled-scrubber-rail">
            <div className="oled-scrubber-fill" style={{ width: `${progressPct}%` }} />
            <span className="oled-scrubber-thumb" style={{ left: `${progressPct}%` }} aria-hidden="true" />
            <input
              type="range"
              className="oled-scrubber-input"
              min={0}
              max={safeDur}
              step={250}
              value={clampedPos}
              aria-label="Progreso de reproducción"
              onChange={(e) => setScrubMs(Number(e.target.value))}
              onPointerUp={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
              onTouchEnd={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
              onKeyUp={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
            />
          </div>
          <div className="oled-times tabular-num">
            <span>{formatDuration(clampedPos)}</span>
            <span>-{formatDuration(remainingMs)}</span>
          </div>
        </div>
      </div>
    </div>
  );
}
