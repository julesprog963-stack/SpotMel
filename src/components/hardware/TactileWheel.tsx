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
import { HardwareButton, triggerHaptic } from "./HardwareButton";

interface TactileWheelProps {
  isPlaying: boolean;
  isLoading: boolean;
  liked: boolean;
  onPlayPause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onVolUp: () => void;
  onVolDown: () => void;
  onBack: () => void;
  onQueue: () => void;
  onHome: () => void;
  onLyrics: () => void;
  onScene: () => void;
  onLike: () => void;
  onSourcePicker: () => void;
}

export function TactileWheel({
  isPlaying,
  isLoading,
  liked,
  onPlayPause,
  onNext,
  onPrev,
  onVolUp,
  onVolDown,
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

  const updateGlow = (e: PointerEvent<HTMLDivElement>) => {
    const el = wheelRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * 100;
    const y = ((e.clientY - rect.top) / rect.height) * 100;
    setGlow({ x: Math.max(0, Math.min(100, x)), y: Math.max(0, Math.min(100, y)), visible: true });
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

      {/* Circular Matte-Black Tactile D-Pad Wheel */}
      <div
        ref={wheelRef}
        className="hw-wheel"
        onPointerDown={updateGlow}
        onPointerMove={(e) => {
          if (e.buttons > 0 || e.pointerType === "touch") updateGlow(e);
        }}
        onPointerUp={() => setGlow((g) => ({ ...g, visible: false }))}
        onPointerCancel={() => setGlow((g) => ({ ...g, visible: false }))}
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
    </div>
  );
}
