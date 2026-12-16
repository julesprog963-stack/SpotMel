import { useRef, useState, type CSSProperties, type PointerEvent } from "react";
import { Pause, Play } from "lucide-react";
import type { Mp3SkinId } from "../../types";
import { triggerHaptic } from "./HardwareButton";
import { SKIN_PALETTES, type SkinLayout } from "./skinAssets";

interface TactileWheelProps {
  skin: Mp3SkinId;
  wheelLayout: SkinLayout["wheel"];
  isPlaying: boolean;
  isLoading: boolean;
  volume: number;
  volOverlayPct: number | null;
  onPlayPause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onVolUp: () => void;
  onVolDown: () => void;
  onRotateVolume: (deltaPct: number) => void;
}

const ROTARY_START_RAD = 0.055;
const ROTARY_STEP_RAD = 0.085;
const RING_R = 46;
const RING_CIRC = 2 * Math.PI * RING_R;

export function TactileWheel({
  skin,
  wheelLayout,
  isPlaying,
  isLoading,
  volume,
  volOverlayPct,
  onPlayPause,
  onNext,
  onPrev,
  onVolUp,
  onVolDown,
  onRotateVolume,
}: TactileWheelProps) {
  const wheelRef = useRef<HTMLDivElement>(null);
  const [isRotating, setIsRotating] = useState(false);
  const [sectorFlash, setSectorFlash] = useState<"up" | "down" | "left" | "right" | null>(null);
  const [pointerAngle, setPointerAngle] = useState<number | null>(null);

  const gestureRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    lastAngle: number;
    totalAbsAngle: number;
    stepAccum: number;
    rotating: boolean;
  } | null>(null);

  const pal = SKIN_PALETTES[skin];
  const activeVol = volOverlayPct ?? volume;
  const volVisible = isRotating || volOverlayPct !== null;
  const arcOffset = RING_CIRC * (1 - Math.max(0, Math.min(100, activeVol)) / 100);

  // Compute dot coordinates along the rim matching volume percentage clockwise from top (-90deg)
  const volRad = (-Math.PI / 2) + (Math.max(0, Math.min(100, activeVol)) / 100) * Math.PI * 2;
  const knobX = 50 + RING_R * Math.cos(volRad);
  const knobY = 50 + RING_R * Math.sin(volRad);

  const flashSector = (dir: "up" | "down" | "left" | "right") => {
    setSectorFlash(dir);
    window.setTimeout(() => setSectorFlash((cur) => (cur === dir ? null : cur)), 180);
  };

  const handleRingPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement | null)?.closest(".hw-wheel-center-hitbox")) return;
    const el = wheelRef.current;
    if (!el) return;

    e.preventDefault();
    try {
      el.setPointerCapture(e.pointerId);
    } catch {
      // ignore if capture unsupported
    }

    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    const angle = Math.atan2(dy, dx);
    setPointerAngle(angle);

    gestureRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      lastAngle: angle,
      totalAbsAngle: 0,
      stepAccum: 0,
      rotating: false,
    };
  };

  const handleRingPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const g = gestureRef.current;
    const el = wheelRef.current;
    if (!g || g.pointerId !== e.pointerId || !el) return;

    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    const angle = Math.atan2(dy, dx);
    setPointerAngle(angle);

    let delta = angle - g.lastAngle;
    if (delta > Math.PI) delta -= Math.PI * 2;
    if (delta < -Math.PI) delta += Math.PI * 2;
    g.lastAngle = angle;

    g.totalAbsAngle += Math.abs(delta);
    g.stepAccum += delta;

    if (!g.rotating && g.totalAbsAngle >= ROTARY_START_RAD) {
      g.rotating = true;
      setIsRotating(true);
      triggerHaptic(8);
    }

    if (g.rotating) {
      let steps = 0;
      while (g.stepAccum >= ROTARY_STEP_RAD) {
        g.stepAccum -= ROTARY_STEP_RAD;
        steps += 1;
      }
      while (g.stepAccum <= -ROTARY_STEP_RAD) {
        g.stepAccum += ROTARY_STEP_RAD;
        steps -= 1;
      }
      if (steps !== 0) {
        triggerHaptic(4);
        onRotateVolume(steps * 2);
      }
    }
  };

  const handleRingPointerEnd = (e: PointerEvent<HTMLDivElement>, cancelled: boolean) => {
    const g = gestureRef.current;
    if (!g || g.pointerId !== e.pointerId) return;

    const el = wheelRef.current;
    try {
      if (el?.hasPointerCapture(e.pointerId)) {
        el.releasePointerCapture(e.pointerId);
      }
    } catch {
      // ignore
    }

    const wasRotating = g.rotating;
    gestureRef.current = null;
    setIsRotating(false);
    setPointerAngle(null);

    if (!cancelled && !wasRotating && el) {
      const rect = el.getBoundingClientRect();
      const cx = rect.left + rect.width / 2;
      const cy = rect.top + rect.height / 2;
      const angle = Math.atan2(e.clientY - cy, e.clientX - cx);
      if (angle >= -Math.PI * 0.75 && angle < -Math.PI * 0.25) {
        flashSector("up");
        triggerHaptic(8);
        onVolUp();
      } else if (angle >= -Math.PI * 0.25 && angle < Math.PI * 0.25) {
        flashSector("right");
        triggerHaptic(10);
        onNext();
      } else if (angle >= Math.PI * 0.25 && angle < Math.PI * 0.75) {
        flashSector("down");
        triggerHaptic(8);
        onVolDown();
      } else {
        flashSector("left");
        triggerHaptic(10);
        onPrev();
      }
    }
  };

  const ringStyle = {
    left: `${wheelLayout.left}%`,
    top: `${wheelLayout.top}%`,
    width: `${wheelLayout.width}%`,
    height: `${wheelLayout.height}%`,
    "--wheel-accent": pal.wheelAccent,
    "--light-angle": `${(pointerAngle ?? 0) + Math.PI / 3}rad`,
    "--center-size": `${wheelLayout.centerPct}%`,
  } as CSSProperties;

  return (
    <div
      ref={wheelRef}
      className="hw-wheel-hitbox"
      style={ringStyle}
      data-rotating={isRotating}
      data-flash={sectorFlash ?? ""}
      aria-label="Rueda táctil: toca arriba/abajo o gira en círculo para volumen, izquierda/derecha para cambiar canción"
      onPointerDown={handleRingPointerDown}
      onPointerMove={handleRingPointerMove}
      onPointerUp={(e) => handleRingPointerEnd(e, false)}
      onPointerCancel={(e) => handleRingPointerEnd(e, true)}
    >
      {/* Visual SVG rotary volume ring arc + moving marker dot around the actual wheel artwork */}
      <svg
        className="hw-wheel-vol-svg"
        viewBox="0 0 100 100"
        data-active={volVisible}
        aria-hidden="true"
      >
        <circle className="hw-wheel-vol-track" cx="50" cy="50" r={RING_R} />
        <circle
          className="hw-wheel-vol-arc"
          cx="50"
          cy="50"
          r={RING_R}
          strokeDasharray={RING_CIRC}
          strokeDashoffset={arcOffset}
          transform="rotate(-90 50 50)"
        />
        <circle className="hw-wheel-vol-knob" cx={knobX} cy={knobY} r="3.4" />
      </svg>

      {pointerAngle !== null && isRotating && (
        <span
          className="hw-wheel-finger-glow"
          style={{
            left: `${50 + 36 * Math.cos(pointerAngle)}%`,
            top: `${50 + 36 * Math.sin(pointerAngle)}%`,
          }}
          aria-hidden="true"
        />
      )}

      {volOverlayPct !== null && (
        <div className="hw-wheel-vol-badge tabular-num" aria-hidden="true">
          VOL {volOverlayPct}%
        </div>
      )}

      {/* Subtle sector press ripple indicators */}
      <span className="hw-wheel-sector-pulse up" data-on={sectorFlash === "up"} aria-hidden="true" />
      <span className="hw-wheel-sector-pulse down" data-on={sectorFlash === "down"} aria-hidden="true" />
      <span className="hw-wheel-sector-pulse left" data-on={sectorFlash === "left"} aria-hidden="true" />
      <span className="hw-wheel-sector-pulse right" data-on={sectorFlash === "right"} aria-hidden="true" />

      {/* Center Play/Pause/Loading button rendered over the cleanly cleared hardware circle */}
      <button
        type="button"
        className="hw-wheel-center-hitbox"
        data-playing={isPlaying}
        style={{ color: pal.centerIconColor }}
        aria-label={isPlaying ? "Pausar" : "Reproducir"}
        onClick={(e) => {
          e.stopPropagation();
          triggerHaptic(14);
          onPlayPause();
        }}
      >
        {isLoading ? (
          <span className="spinner-xs" aria-hidden="true" />
        ) : isPlaying ? (
          <Pause size={24} fill="currentColor" />
        ) : (
          <Play size={24} fill="currentColor" style={{ marginLeft: 2 }} />
        )}
      </button>
    </div>
  );
}
