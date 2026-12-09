import { useEffect, useRef, useState } from "react";
import { Layers } from "lucide-react";
import spotmelLogo from "../../assets/spotmel-logo.png";
import { api } from "../../api";
import { useSpotMelStore } from "../../store/useSpotMelStore";
import type { Mp3SkinId, PlayerStateSnapshot, Track } from "../../types";
import { OledDisplay } from "./OledDisplay";
import { PixelArtBackdrop } from "./PixelArtBackdrop";
import { TactileWheel } from "./TactileWheel";

const SKIN_BRAND_LABEL: Record<Mp3SkinId, string> = {
  walkman: "SPOTMEL",
  atomic: "ATOMIC // 98",
  gameboy: "SPOTMEL DMG",
  classic: "CLASSIC MP3",
  cyber: "CYBER DECK",
  cassette: "TAPE DECK 84",
  minimal: "STUDIO",
  titanium: "HI-FI TITANIUM",
};

interface HardwareChassisProps {
  track: Track;
  player: PlayerStateSnapshot | null;
  isPlaying: boolean;
  isLoading: boolean;
  posMs: number;
  durMs: number;
  liked: boolean;
  onClose: () => void;
  onSeek: (ms: number) => void;
  onToggleLike: () => void;
  onSourcePicker: () => void;
}

export function HardwareChassis({
  track,
  player,
  isPlaying,
  isLoading,
  posMs,
  durMs,
  liked,
  onClose,
  onSeek,
  onToggleLike,
  onSourcePicker,
}: HardwareChassisProps) {
  const {
    pixelScene,
    sceneIntensity,
    mp3Skin,
    settings,
    setPlayerState,
    setRightPanel,
    setSceneDrawerOpen,
    setSkinDrawerOpen,
    navigate,
    showToast,
  } = useSpotMelStore();

  const swipeStartY = useRef<number | null>(null);
  const [volOverlayPct, setVolOverlayPct] = useState<number | null>(null);
  const volRef = useRef<number>(player?.volume ?? 85);
  const volSyncTimerRef = useRef<number | null>(null);
  const volHudTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (typeof player?.volume === "number" && volOverlayPct === null) {
      volRef.current = player.volume;
    }
  }, [player?.volume, volOverlayPct]);

  useEffect(() => {
    return () => {
      if (volSyncTimerRef.current !== null) window.clearTimeout(volSyncTimerRef.current);
      if (volHudTimerRef.current !== null) window.clearTimeout(volHudTimerRef.current);
    };
  }, []);

  const historyLen = player?.history.length ?? 0;
  const upcomingLen = (player?.nextInQueue.length ?? 0) + (player?.contextQueue.length ?? 0);
  const queueIndex = historyLen + 1;
  const queueTotal = historyLen + 1 + upcomingLen;

  const applyVolumeStep = (delta: number, showToastNotice = false) => {
    const next = Math.max(0, Math.min(100, volRef.current + delta));
    volRef.current = next;
    setVolOverlayPct(next);
    if (player) {
      setPlayerState({ ...player, volume: next });
    }
    if (showToastNotice) {
      showToast(`Volumen ${next}%`);
    }

    if (volHudTimerRef.current !== null) window.clearTimeout(volHudTimerRef.current);
    volHudTimerRef.current = window.setTimeout(() => {
      setVolOverlayPct(null);
    }, 1150);

    if (volSyncTimerRef.current !== null) window.clearTimeout(volSyncTimerRef.current);
    volSyncTimerRef.current = window.setTimeout(() => {
      void api.setVolume(volRef.current).then(setPlayerState);
    }, 55);
  };

  const handleToggleShuffle = () => {
    const current = player?.shuffleMode ?? "off";
    const pref = settings?.shufflePreference;
    const targetMode =
      current === "off"
        ? pref && pref !== "off"
          ? pref
          : "classic"
        : "off";
    void api.setShuffleMode(targetMode).then((snap) => {
      setPlayerState(snap);
      showToast(
        targetMode === "off"
          ? "Aleatorio desactivado"
          : targetMode === "smart_shuffle"
            ? "Smart Shuffle activado"
            : "Aleatorio activado",
      );
    });
  };

  const showTopJack = mp3Skin === "walkman" || mp3Skin === "classic" || mp3Skin === "titanium";
  const showSideCrowns = mp3Skin === "minimal" || mp3Skin === "titanium" || mp3Skin === "cassette";

  return (
    <div
      className="hw-overlay"
      role="dialog"
      aria-label="Reproductor MP3 SpotMel"
      onTouchStart={(e) => {
        const t = e.touches[0];
        if (t && t.clientY < 260) swipeStartY.current = t.clientY;
      }}
      onTouchEnd={(e) => {
        const start = swipeStartY.current;
        swipeStartY.current = null;
        const t = e.changedTouches[0];
        if (start !== null && t && t.clientY - start > 95) {
          onClose();
        }
      }}
    >
      <PixelArtBackdrop
        scene={pixelScene}
        pageContext="player"
        intensity={sceneIntensity}
        className="hw-overlay-bg"
      />

      <div className="hw-chassis-shell" data-skin={mp3Skin}>
        {showTopJack && <span className="hw-top-jack" aria-hidden="true" />}
        {mp3Skin === "gameboy" && (
          <div className="dmg-power-switch" aria-hidden="true">
            <span>◀ OFF•ON ▶</span>
          </div>
        )}
        {showSideCrowns && (
          <div className="hw-side-crowns" data-skin={mp3Skin} aria-hidden="true">
            <span className="hw-side-crown primary" />
            {mp3Skin === "cassette" && <span className="hw-side-crown secondary" />}
          </div>
        )}

        {(mp3Skin === "atomic" || mp3Skin === "cyber") && (
          <svg
            className="atomic-pcb-bg"
            viewBox="0 0 360 640"
            preserveAspectRatio="none"
            aria-hidden="true"
          >
            <defs>
              <pattern id="pcbGrid" width="24" height="24" patternUnits="userSpaceOnUse">
                <path
                  d="M 24 0 L 0 0 0 24"
                  fill="none"
                  stroke={
                    mp3Skin === "cyber"
                      ? "rgba(34, 211, 238, 0.08)"
                      : "rgba(167, 243, 208, 0.08)"
                  }
                  strokeWidth="0.7"
                />
              </pattern>
            </defs>
            <rect width="360" height="640" fill="url(#pcbGrid)" />
            {mp3Skin === "atomic" ? (
              <>
                {/* Copper ribbon flex at top */}
                <rect x="128" y="6" width="104" height="34" rx="4" fill="rgba(180, 96, 36, 0.45)" stroke="rgba(251, 191, 36, 0.4)" />
                {/* Exposed PCB green board & ribbon flex */}
                <rect x="22" y="255" width="316" height="350" rx="14" fill="rgba(14, 58, 43, 0.68)" stroke="rgba(110, 231, 183, 0.24)" strokeWidth="1.2" />
                <rect x="135" y="268" width="90" height="58" rx="4" fill="rgba(180, 96, 36, 0.52)" stroke="rgba(251, 191, 36, 0.4)" />
                <rect x="122" y="260" width="116" height="16" rx="3" fill="rgba(226, 232, 240, 0.42)" />
                <rect x="46" y="510" width="46" height="46" rx="4" fill="rgba(15, 23, 42, 0.85)" stroke="rgba(226, 232, 240, 0.28)" />
                <rect x="262" y="505" width="52" height="52" rx="4" fill="rgba(15, 23, 42, 0.85)" stroke="rgba(226, 232, 240, 0.28)" />
                <rect x="42" y="346" width="38" height="24" rx="3" fill="rgba(15, 23, 42, 0.8)" stroke="rgba(251, 191, 36, 0.3)" />
                <rect x="280" y="346" width="38" height="24" rx="3" fill="rgba(15, 23, 42, 0.8)" stroke="rgba(251, 191, 36, 0.3)" />
                <path d="M 69 510 L 69 440 L 118 395 L 118 330" fill="none" stroke="rgba(110, 231, 183, 0.34)" strokeWidth="1.6" />
                <path d="M 288 505 L 288 430 L 240 390 L 240 330" fill="none" stroke="rgba(110, 231, 183, 0.34)" strokeWidth="1.6" />
                <path d="M 92 532 L 150 532 L 170 560 L 262 560" fill="none" stroke="rgba(251, 191, 36, 0.28)" strokeWidth="1.4" />
                <circle cx="28" cy="28" r="7" fill="rgba(216, 180, 254, 0.24)" stroke="rgba(233, 213, 255, 0.45)" />
                <circle cx="332" cy="28" r="7" fill="rgba(216, 180, 254, 0.24)" stroke="rgba(233, 213, 255, 0.45)" />
                <circle cx="28" cy="608" r="7" fill="rgba(216, 180, 254, 0.24)" stroke="rgba(233, 213, 255, 0.45)" />
                <circle cx="332" cy="608" r="7" fill="rgba(216, 180, 254, 0.24)" stroke="rgba(233, 213, 255, 0.45)" />
              </>
            ) : (
              <>
                {/* Dark smoked PCB with SMD IC chips & glowing cyan/gold traces */}
                <rect x="26" y="310" width="44" height="36" rx="4" fill="rgba(10, 14, 22, 0.9)" stroke="rgba(148, 163, 184, 0.3)" />
                <rect x="290" y="310" width="44" height="36" rx="4" fill="rgba(10, 14, 22, 0.9)" stroke="rgba(148, 163, 184, 0.3)" />
                <rect x="34" y="492" width="42" height="46" rx="4" fill="rgba(10, 14, 22, 0.9)" stroke="rgba(148, 163, 184, 0.3)" />
                <rect x="284" y="492" width="42" height="46" rx="4" fill="rgba(10, 14, 22, 0.9)" stroke="rgba(148, 163, 184, 0.3)" />
                <rect x="18" y="395" width="18" height="12" rx="2" fill="rgba(226, 232, 240, 0.35)" />
                <rect x="324" y="395" width="18" height="12" rx="2" fill="rgba(226, 232, 240, 0.35)" />
                <path d="M 48 346 L 48 492 M 312 346 L 312 492" fill="none" stroke="rgba(212, 175, 55, 0.26)" strokeWidth="1.5" />
                <path d="M 76 530 L 122 572 L 238 572 L 284 530" fill="none" stroke="rgba(34, 211, 238, 0.3)" strokeWidth="1.6" />
                <circle cx="28" cy="28" r="6" fill="rgba(148, 163, 184, 0.22)" stroke="rgba(226, 232, 240, 0.36)" />
                <circle cx="332" cy="28" r="6" fill="rgba(148, 163, 184, 0.22)" stroke="rgba(226, 232, 240, 0.36)" />
                <circle cx="28" cy="612" r="6" fill="rgba(148, 163, 184, 0.22)" stroke="rgba(226, 232, 240, 0.36)" />
                <circle cx="332" cy="612" r="6" fill="rgba(148, 163, 184, 0.22)" stroke="rgba(226, 232, 240, 0.36)" />
              </>
            )}
          </svg>
        )}

        <div className="hw-chassis-top-rim">
          <span className="hw-grab-bar" aria-hidden="true" />
          <div className="hw-top-rim-row">
            <span className="hw-brand-engraving">
              <img src={spotmelLogo} alt="" className="hw-brand-logo" />
              {SKIN_BRAND_LABEL[mp3Skin]}
            </span>
            <button
              type="button"
              className="hw-skin-pill"
              aria-label="Personalizar estilo de reproductor MP3"
              onClick={() => setSkinDrawerOpen(true)}
            >
              <Layers size={13} />
              <span>ESTILO</span>
            </button>
          </div>
        </div>

        <OledDisplay
          track={track}
          skin={mp3Skin}
          isPlaying={isPlaying}
          isLoading={isLoading}
          posMs={posMs}
          durMs={durMs}
          shuffleMode={player?.shuffleMode ?? "off"}
          repeatMode={player?.repeatMode ?? "off"}
          queueIndex={queueIndex}
          queueTotal={queueTotal}
          contextLabel={player?.contextLabel}
          muted={player?.muted}
          volOverlayPct={volOverlayPct}
          onToggleShuffle={handleToggleShuffle}
          onSeek={onSeek}
        />

        <TactileWheel
          skin={mp3Skin}
          isPlaying={isPlaying}
          isLoading={isLoading}
          liked={liked}
          onPlayPause={() => void api.togglePlayPause().then(setPlayerState)}
          onNext={() => void api.nextTrack().then(setPlayerState)}
          onPrev={() => void api.previousTrack().then(setPlayerState)}
          onVolUp={() => applyVolumeStep(8, true)}
          onVolDown={() => applyVolumeStep(-8, true)}
          onRotateVolume={(deltaPct) => applyVolumeStep(deltaPct, false)}
          onBack={onClose}
          onQueue={() => {
            onClose();
            setRightPanel("queue");
          }}
          onHome={() => {
            onClose();
            navigate({ page: "home" });
          }}
          onLyrics={() => {
            onClose();
            navigate({ page: "lyrics" });
          }}
          onScene={() => setSceneDrawerOpen(true)}
          onLike={onToggleLike}
          onSourcePicker={onSourcePicker}
        />
      </div>
    </div>
  );
}
