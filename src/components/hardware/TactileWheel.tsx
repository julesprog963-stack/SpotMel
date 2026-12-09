import { useRef, useState, type PointerEvent } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Heart,
  Home,
  ListMusic,
  Mic2,
  Pause,
  Play,
  SlidersHorizontal,
  Sparkles,
  Undo2,
} from "lucide-react";
import type { Mp3SkinId } from "../../types";
import { HardwareButton, triggerHaptic } from "./HardwareButton";

interface TactileWheelProps {
  skin: Mp3SkinId;
  isPlaying: boolean;
  isLoading: boolean;
  liked: boolean;
  onPlayPause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onVolUp: () => void;
  onVolDown: () => void;
  onRotateVolume: (deltaPct: number) => void;
  onBack: () => void;
  onQueue: () => void;
  onHome: () => void;
  onLyrics: () => void;
  onScene: () => void;
  onLike: () => void;
  onSourcePicker: () => void;
}

const ROTARY_START_RAD = 0.14;
const ROTARY_STEP_RAD = 0.11;

export function TactileWheel({
  skin,
  isPlaying,
  isLoading,
  liked,
  onPlayPause,
  onNext,
  onPrev,
  onVolUp,
  onVolDown,
  onRotateVolume,
  onBack,
  onQueue,
  onHome,
  onLyrics,
  onScene,
  onLike,
  onSourcePicker,
}: TactileWheelProps) {
  const wheelRef = useRef<HTMLDivElement>(null);
  const [glow, setGlow] = useState<{ x: number; y: number; visible: boolean }>({
    x: 50,
    y: 50,
    visible: false,
  });
  const [isRotating, setIsRotating] = useState(false);

  const dragRef = useRef<{
    pointerId: number;
    lastAngle: number;
    totalAbsAngle: number;
    stepAccum: number;
    rotating: boolean;
  } | null>(null);
  const suppressClickRef = useRef(false);

  const updateGlow = (e: PointerEvent<HTMLDivElement>) => {
    const el = wheelRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * 100;
    const y = ((e.clientY - rect.top) / rect.height) * 100;
    setGlow({ x: Math.max(0, Math.min(100, x)), y: Math.max(0, Math.min(100, y)), visible: true });
  };

  const onWheelPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    updateGlow(e);
    const el = wheelRef.current;
    if (!el) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".hw-wheel-center")) return;

    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    const radius = Math.hypot(dx, dy);
    if (radius < 36) return;

    dragRef.current = {
      pointerId: e.pointerId,
      lastAngle: Math.atan2(dy, dx),
      totalAbsAngle: 0,
      stepAccum: 0,
      rotating: false,
    };
  };

  const onWheelPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (e.buttons > 0 || e.pointerType === "touch") updateGlow(e);
    const drag = dragRef.current;
    const el = wheelRef.current;
    if (!drag || drag.pointerId !== e.pointerId || !el) return;

    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const angle = Math.atan2(e.clientY - cy, e.clientX - cx);
    let delta = angle - drag.lastAngle;
    if (delta > Math.PI) delta -= Math.PI * 2;
    if (delta < -Math.PI) delta += Math.PI * 2;
    drag.lastAngle = angle;

    drag.totalAbsAngle += Math.abs(delta);
    drag.stepAccum += delta;

    if (!drag.rotating && drag.totalAbsAngle >= ROTARY_START_RAD) {
      drag.rotating = true;
      suppressClickRef.current = true;
      setIsRotating(true);
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        // ignore if pointer already ended
      }
      triggerHaptic(8);
    }

    if (drag.rotating) {
      let steps = 0;
      while (drag.stepAccum >= ROTARY_STEP_RAD) {
        drag.stepAccum -= ROTARY_STEP_RAD;
        steps += 1;
      }
      while (drag.stepAccum <= -ROTARY_STEP_RAD) {
        drag.stepAccum += ROTARY_STEP_RAD;
        steps -= 1;
      }
      if (steps !== 0) {
        triggerHaptic(4);
        onRotateVolume(steps * 2);
      }
    }
  };

  const endWheelGesture = (e: PointerEvent<HTMLDivElement>) => {
    setGlow((g) => ({ ...g, visible: false }));
    const drag = dragRef.current;
    if (drag && drag.pointerId === e.pointerId) {
      if (drag.rotating) {
        window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 120);
      }
      try {
        if (wheelRef.current?.hasPointerCapture(e.pointerId)) {
          wheelRef.current.releasePointerCapture(e.pointerId);
        }
      } catch {
        // ignore
      }
      dragRef.current = null;
      setIsRotating(false);
    }
  };

  return (
    <div className="hw-controls-panel">
      {/* Upper satellite row: BACK (left) & OPTION/COLA (right) */}
      <div className="hw-satellites-row">
        <HardwareButton label="BACK" variant="satellite" aria-label="Minimizar" onClick={onBack}>
          <Undo2 size={18} />
        </HardwareButton>

        <div className="hw-engraved-center-tag">WALKMAN // DIGITAL</div>

        <HardwareButton label="OPTION" variant="satellite" aria-label="Cola" onClick={onQueue}>
          <ListMusic size={18} />
        </HardwareButton>
      </div>

      {/* Circular Tactile D-Pad + Rotary Volume Wheel */}
      <div className="hw-wheel-stage">
        <div
          ref={wheelRef}
          className="hw-wheel"
          data-rotating={isRotating}
          onClickCapture={(e) => {
            if (suppressClickRef.current) {
              e.stopPropagation();
              e.preventDefault();
            }
          }}
          onPointerDown={onWheelPointerDown}
          onPointerMove={onWheelPointerMove}
          onPointerUp={endWheelGesture}
          onPointerCancel={endWheelGesture}
          onPointerLeave={() => setGlow((g) => ({ ...g, visible: false }))}
        >
          <div
            className="hw-wheel-glow"
            data-visible={glow.visible}
            style={{
              background: `radial-gradient(circle at ${glow.x}% ${glow.y}%, rgba(127, 179, 230, 0.28) 0%, transparent 56%)`,
            }}
            aria-hidden="true"
          />

          <button
            type="button"
            className="hw-wheel-dir hw-dir-up"
            aria-label="Subir volumen"
            title="Subir volumen (o gira el círculo)"
            onClick={() => {
              triggerHaptic(7);
              onVolUp();
            }}
          >
            <ChevronUp size={20} />
          </button>

          <button
            type="button"
            className="hw-wheel-dir hw-dir-down"
            aria-label="Bajar volumen"
            title="Bajar volumen (o gira el círculo)"
            onClick={() => {
              triggerHaptic(7);
              onVolDown();
            }}
          >
            <ChevronDown size={20} />
          </button>

          <button
            type="button"
            className="hw-wheel-dir hw-dir-left"
            aria-label="Canción anterior"
            onClick={() => {
              triggerHaptic(10);
              onPrev();
            }}
          >
            <ChevronLeft size={22} />
          </button>

          <button
            type="button"
            className="hw-wheel-dir hw-dir-right"
            aria-label="Siguiente canción"
            onClick={() => {
              triggerHaptic(10);
              onNext();
            }}
          >
            <ChevronRight size={22} />
          </button>

          <button
            type="button"
            className="hw-wheel-center"
            data-playing={isPlaying}
            aria-label={isPlaying ? "Pausar" : "Reproducir"}
            onClick={() => {
              triggerHaptic(12);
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

        {skin === "gameboy" && (
          <div className="dmg-speaker-grille" aria-hidden="true">
            <i />
            <i />
            <i />
            <i />
            <i />
          </div>
        )}
      </div>

      {/* Engraved lower hardware function deck */}
      <div className="hw-micro-deck">
        <HardwareButton label="HOME" variant="micro" aria-label="Ir a Inicio" onClick={onHome}>
          <Home size={15} />
        </HardwareButton>
        <HardwareButton label="LYRICS" variant="micro" aria-label="Ver letra" onClick={onLyrics}>
          <Mic2 size={15} />
        </HardwareButton>
        <HardwareButton
          label="LIKE"
          variant="micro"
          active={liked}
          aria-label={liked ? "Quitar Me gusta" : "Dar Me gusta"}
          onClick={onLike}
        >
          <Heart size={15} fill={liked ? "currentColor" : "none"} />
        </HardwareButton>
        <HardwareButton label="SCENE" variant="micro" aria-label="Cambiar paisaje pixel art" onClick={onScene}>
          <Sparkles size={15} />
        </HardwareButton>
        <HardwareButton label="SRC" variant="micro" aria-label="Cambiar fuente audio" onClick={onSourcePicker}>
          <SlidersHorizontal size={15} />
        </HardwareButton>
      </div>

      {skin === "gameboy" && (
        <div className="dmg-phones-notch" aria-hidden="true">
          <span>PHONES</span>
        </div>
      )}
    </div>
  );
}
