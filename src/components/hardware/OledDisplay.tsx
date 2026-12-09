import { useEffect, useRef, useState } from "react";
import { Disc3, Repeat, Repeat1, Shuffle, Sparkles, Volume2, VolumeX } from "lucide-react";
import { formatDuration } from "../../api";
import type { Mp3SkinId, RepeatMode, ShuffleMode, Track } from "../../types";
import { triggerHaptic } from "./HardwareButton";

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
  muted?: boolean;
  volOverlayPct: number | null;
  onToggleShuffle: () => void;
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
  muted,
  volOverlayPct,
  onToggleShuffle,
  onSeek,
}: OledDisplayProps) {
  const safeDur = Math.max(durMs, 1);
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const [holdPosMs, setHoldPosMs] = useState<number | null>(null);
  const holdTimerRef = useRef<number | null>(null);
  const railRef = useRef<HTMLDivElement>(null);
  const activePointerId = useRef<number | null>(null);
  const isShuffleOn = shuffleMode !== "off";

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

  const clientXToMs = (clientX: number) => {
    const rail = railRef.current;
    if (!rail) return clampedPos;
    const rect = rail.getBoundingClientRect();
    const width = Math.max(1, rect.width);
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / width));
    return Math.round(ratio * safeDur);
  };

  const commitSeek = (targetMs: number) => {
    setScrubMs(null);
    setHoldPosMs(targetMs);
    if (holdTimerRef.current !== null) window.clearTimeout(holdTimerRef.current);
    holdTimerRef.current = window.setTimeout(() => {
      setHoldPosMs(null);
    }, 450);
    onSeek(targetMs);
  };

  return (
    <div className="oled-bezel" data-skin={skin}>
      {skin === "gameboy" && (
        <div className="dmg-bezel-header" aria-hidden="true">
          <span className="dmg-stripes" />
          <span className="dmg-bezel-title">DOT MATRIX MUSIC PLAYER</span>
          <span className="dmg-stripes short" />
        </div>
      )}

      <div className="oled-bezel-stage" data-skin={skin}>
        {skin === "gameboy" && (
          <div className="dmg-battery-col" aria-hidden="true">
            <span className="dmg-battery-led" />
            <span className="dmg-battery-txt">BATTERY</span>
          </div>
        )}

        <div className="oled-screen">
          {/* Hardware status strip */}
          <div className="oled-status-bar">
            <span className="oled-status-left">
              <span className="oled-led-dot" data-playing={isPlaying} data-loading={isLoading} />
              <span>{isLoading ? "CARGANDO" : isPlaying ? "REPRODUCIENDO AHORA" : "EN PAUSA"}</span>
            </span>
            <span className="oled-status-icons">
              <button
                type="button"
                className="oled-shuffle-btn"
                data-active={isShuffleOn}
                aria-label={isShuffleOn ? "Desactivar música aleatoria" : "Activar música aleatoria"}
                aria-pressed={isShuffleOn}
                title={isShuffleOn ? "Aleatorio activado (toca para desactivar)" : "Activar música aleatoria"}
                onClick={() => {
                  triggerHaptic(8);
                  onToggleShuffle();
                }}
              >
                {shuffleMode === "smart_shuffle" ? <Sparkles size={11} /> : <Shuffle size={11} />}
                <span>{isShuffleOn ? "ALEAT ON" : "ALEAT"}</span>
              </button>
              {repeatMode !== "off" && (
                <span className="oled-status-pill" title="Repetir">
                  {repeatMode === "track" ? <Repeat1 size={11} /> : <Repeat size={11} />}
                </span>
              )}
            </span>
          </div>

          {volOverlayPct !== null && (
            <div className="oled-vol-hud" role="status" aria-live="polite">
              {muted || volOverlayPct === 0 ? <VolumeX size={13} /> : <Volume2 size={13} />}
              <span className="oled-vol-label">VOL</span>
              <div className="oled-vol-bar">
                <span style={{ width: `${volOverlayPct}%` }} />
              </div>
              <span className="oled-vol-pct tabular-num">{volOverlayPct}%</span>
            </div>
          )}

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
              <span className="cassette-bridge">C-90 • METAL</span>
              <span className="cassette-reel" />
            </div>
          )}

          {/* Direct pointer-capture scrubber for smooth zero-lag scrubbing */}
          <div className="oled-scrubber-wrap" data-scrubbing={scrubMs !== null}>
            <div
              ref={railRef}
              className="oled-scrubber-touch"
              role="slider"
              tabIndex={0}
              aria-label="Progreso de reproducción"
              aria-valuemin={0}
              aria-valuemax={safeDur}
              aria-valuenow={clampedPos}
              onPointerDown={(e) => {
                e.preventDefault();
                activePointerId.current = e.pointerId;
                e.currentTarget.setPointerCapture(e.pointerId);
                triggerHaptic(6);
                setScrubMs(clientXToMs(e.clientX));
              }}
              onPointerMove={(e) => {
                if (activePointerId.current !== e.pointerId) return;
                setScrubMs(clientXToMs(e.clientX));
              }}
              onPointerUp={(e) => {
                if (activePointerId.current !== e.pointerId) return;
                activePointerId.current = null;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                const target = clientXToMs(e.clientX);
                triggerHaptic(8);
                commitSeek(target);
              }}
              onPointerCancel={(e) => {
                if (activePointerId.current !== e.pointerId) return;
                activePointerId.current = null;
                setScrubMs(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight") {
                  e.preventDefault();
                  commitSeek(Math.min(safeDur, clampedPos + 5000));
                } else if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  commitSeek(Math.max(0, clampedPos - 5000));
                }
              }}
            >
              <div className="oled-scrubber-rail">
                <div className="oled-scrubber-fill" style={{ width: `${progressPct}%` }} />
                <span className="oled-scrubber-thumb" style={{ left: `${progressPct}%` }} aria-hidden="true" />
              </div>
            </div>
            <div className="oled-times tabular-num">
              <span>{formatDuration(clampedPos)}</span>
              <span>-{formatDuration(remainingMs)}</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
