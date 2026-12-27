import { MiniTitle } from "../MiniTitle";
import { CoverImage } from "../CoverImage";
import { useEffect, useRef, useState } from "react";
import {
  Disc3,
  Repeat,
  Repeat1,
  Shuffle,
  Sparkles,
  Volume2,
  VolumeX,
} from "lucide-react";
import { formatDuration } from "../../api";
import { useT } from "../../store/useSpotMelStore";
import type { Mp3SkinId, RepeatMode, ShuffleMode, Track } from "../../types";
import { triggerHaptic } from "./HardwareButton";
import { SKIN_PALETTES } from "./skinAssets";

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
  volume: number;
  muted?: boolean;
  volOverlayPct: number | null;
  onToggleShuffle: () => void;
  onSeek: (ms: number) => void;
  onOpenContext?: () => void;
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
  volume,
  muted,
  volOverlayPct,
  onToggleShuffle,
  onSeek,
  onOpenContext,
}: OledDisplayProps) {
  const { t } = useT();
  const safeDur = Math.max(durMs, 1);
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const [holdPosMs, setHoldPosMs] = useState<number | null>(null);
  const holdTimerRef = useRef<number | null>(null);
  const railRef = useRef<HTMLDivElement>(null);
  const activePointerId = useRef<number | null>(null);
  const isShuffleOn = shuffleMode !== "off";
  const pal = SKIN_PALETTES[skin];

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
  const shownVol = volOverlayPct ?? (muted ? 0 : volume);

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
    <div
      className="hw-oled-live"
      data-skin={skin}
      data-light={Boolean(pal.isLightScreen)}
      style={
        {
          "--oled-accent": pal.accent,
          "--oled-on-accent": pal.onAccent,
          "--oled-fg": pal.textPrimary,
          "--oled-fg-2": pal.textSecondary,
          "--oled-fg-3": pal.textMuted,
        } as React.CSSProperties
      }
    >
      {/* Top status bar with high-contrast Shuffle toggle button */}
      <div className="hw-oled-status">
        <span className="hw-oled-status-left">
          <span className="hw-oled-dot" data-playing={isPlaying} data-loading={isLoading} />
          <span className="hw-oled-state-txt">
            {isLoading ? t("hw.status.loading") : isPlaying ? t("hw.status.playing") : t("hw.status.paused")}
          </span>
        </span>

        <span className="hw-oled-status-right">
          <button
            type="button"
            className="hw-oled-shuffle-btn"
            data-active={isShuffleOn}
            data-smart={shuffleMode === "smart_shuffle"}
            aria-label={t("hw.shuffleTitle")}
            aria-pressed={isShuffleOn}
            title={t("hw.shuffleTitle")}
            onClick={(e) => {
              e.stopPropagation();
              triggerHaptic(8);
              onToggleShuffle();
            }}
          >
            {shuffleMode === "smart_shuffle" ? <Sparkles size={12} /> : <Shuffle size={12} />}
            <span>
              {shuffleMode === "smart_shuffle"
                ? t("hw.shuffleLabelRecs")
                : isShuffleOn
                  ? t("hw.shuffleLabelOn")
                  : t("hw.shuffleLabelOff")}
            </span>
          </button>

          {repeatMode !== "off" && (
            <span className="hw-oled-repeat-pill" title={t("player.repeat")}>
              {repeatMode === "track" ? <Repeat1 size={11} /> : <Repeat size={11} />}
            </span>
          )}
        </span>
      </div>

      {/* Main track layout (Hero centered for Studio Modern, side-by-side 3D art for others) */}
      <div className="hw-oled-body" data-layout={skin === "minimal" ? "hero" : "classic"}>
        <div className="hw-oled-cover-col" data-playing={isPlaying}>
          <div className="hw-oled-cover-frame">
            {track.coverUrl ? (
              <CoverImage size={160} src={track.coverUrl} alt={track.title} className="hw-oled-cover" />
            ) : (
              <div className="hw-oled-cover fallback">
                <Disc3 size={28} />
              </div>
            )}
            <div className="hw-oled-cover-glint" aria-hidden="true" />
          </div>
          {track.coverUrl && skin !== "minimal" && (
            <CoverImage size={160}
              src={track.coverUrl}
              alt=""
              aria-hidden="true"
              className="hw-oled-cover-reflect"
            />
          )}
        </div>

        <div className="hw-oled-meta">
          <h2 className="hw-oled-title"><MiniTitle key={track.title} title={track.title} /></h2>
          <p className="hw-oled-artist">
            {track.artists.map((a) => a.name).join(", ") || t("hw.unknownArtist")}
          </p>
          {(() => {
            const subLabel = contextLabel
              ? t("hw.playingFrom", { label: contextLabel })
              : track.album?.name || "SpotMel";
            if (!onOpenContext) {
              return <p className="hw-oled-album">{subLabel}</p>;
            }
            return (
              <button
                type="button"
                className="hw-oled-album"
                aria-label={t("hw.openContextAria", { label: contextLabel || subLabel })}
                style={{
                  background: "transparent",
                  border: 0,
                  padding: 0,
                  textAlign: "left",
                  cursor: "pointer",
                  display: "block",
                  width: "100%",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                  color: "var(--accent)",
                  textDecoration: "underline",
                  textDecorationColor: "var(--accent-soft)",
                  textUnderlineOffset: "2px",
                }}
                onClick={(e) => {
                  e.stopPropagation();
                  triggerHaptic(8);
                  onOpenContext();
                }}
              >
                {subLabel} ›
              </button>
            );
          })()}

          <div className="hw-oled-tech">
            <span className="hw-oled-counter tabular-num">{trackCounter}</span>
            <span className="hw-oled-vol-chip tabular-num" title={t("hw.volumeTooltip")}>
              {muted || shownVol === 0 ? <VolumeX size={10} /> : <Volume2 size={10} />}
              <span>{shownVol}%</span>
            </span>
            <span className="hw-oled-eq" data-playing={isPlaying} aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
              <i />
            </span>
          </div>
        </div>
      </div>

      {/* Twin spinning cassette reels on Tape Deck 84 */}
      {skin === "cassette" && (
        <div className="hw-cassette-window" data-playing={isPlaying} aria-hidden="true">
          <span className="hw-cassette-reel" />
          <span className="hw-cassette-bridge">C-90 · METAL</span>
          <span className="hw-cassette-reel" />
        </div>
      )}

      {/* Floating live visual Volume HUD when turning the circular dial or pressing Vol+/- */}
      {volOverlayPct !== null && (
        <div className="hw-oled-vol-hud" role="status" aria-live="polite">
          {muted || volOverlayPct === 0 ? <VolumeX size={14} /> : <Volume2 size={14} />}
          <span className="hw-oled-vol-hud-label">VOL</span>
          <div className="hw-oled-vol-hud-track">
            <span style={{ width: `${volOverlayPct}%` }} />
          </div>
          <span className="hw-oled-vol-hud-pct tabular-num">{volOverlayPct}%</span>
        </div>
      )}

      {/* Smooth pointer-capture scrubber */}
      <div className="hw-oled-scrub" data-scrubbing={scrubMs !== null}>
        <div
          ref={railRef}
          className="hw-oled-scrub-touch"
          role="slider"
          tabIndex={0}
          aria-label={t("player.progressAria")}
          aria-valuemin={0}
          aria-valuemax={safeDur}
          aria-valuenow={clampedPos}
          onPointerDown={(e) => {
            e.preventDefault();
            e.stopPropagation();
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
          <div className="hw-oled-scrub-rail">
            <div className="hw-oled-scrub-fill" style={{ width: `${progressPct}%` }} />
            <span className="hw-oled-scrub-thumb" style={{ left: `${progressPct}%` }} aria-hidden="true" />
          </div>
        </div>
        <div className="hw-oled-times tabular-num">
          <span>{formatDuration(clampedPos)}</span>
          <span>-{formatDuration(remainingMs)}</span>
        </div>
      </div>
    </div>
  );
}
