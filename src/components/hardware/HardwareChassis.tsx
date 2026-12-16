import { useEffect, useId, useRef, useState, type CSSProperties, type TouchEvent } from "react";
import { api } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { Mp3SkinId, PlayerStateSnapshot, Track } from "../../types";
import { resolveContextRoute } from "../../utils/contextRoute";
import { triggerHaptic } from "./HardwareButton";
import { SkinImage } from "./SkinImage";
import { OledDisplay } from "./OledDisplay";
import { SKIN_ARTWORK, SKIN_ARTWORK_LIKED, SKIN_LAYOUTS, SKIN_PALETTES, type PctRect } from "./skinAssets";
import { TactileWheel } from "./TactileWheel";
import { TrackActionSheet } from "./TrackActionSheet";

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

const pctStyle = (r: PctRect): CSSProperties => ({
  left: `${r.left}%`,
  top: `${r.top}%`,
  width: `${r.width}%`,
  height: `${r.height}%`,
});

// The chassis artwork includes a placeholder display. Cut out its glass
// in normalized coordinates so the same opening fits both artwork states.
function chassisCutout(screen: typeof SKIN_LAYOUTS.atomic.screen, aspectRatio: number) {
  const left = screen.left / 100;
  const top = screen.top / 100;
  const right = left + screen.width / 100;
  const bottom = top + screen.height / 100;
  const rx = screen.radius / 100;
  const ry = rx * aspectRatio;
  return [
    "M0 0 H1 V1 H0 Z",
    `M${left + rx} ${top} H${right - rx} Q${right} ${top} ${right} ${top + ry}`,
    `V${bottom - ry} Q${right} ${bottom} ${right - rx} ${bottom}`,
    `H${left + rx} Q${left} ${bottom} ${left} ${bottom - ry}`,
    `V${top + ry} Q${left} ${top} ${left + rx} ${top} Z`,
  ].join(" ");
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
  const { t } = useT();
  const {
    mp3Skin,
    history,
    historyIndex,
    playlists,
    settings,
    setPlayerState,
    setRightPanel,
    setSceneDrawerOpen,
    setSkinDrawerOpen,
    navigate,
    showToast,
  } = useSpotMelStore();

  const [volOverlayPct, setVolOverlayPct] = useState<number | null>(null);
  const volRef = useRef<number>(player?.volume ?? 85);
  const volSyncTimerRef = useRef<number | null>(null);
  const volHudTimerRef = useRef<number | null>(null);

  const [dragY, setDragY] = useState(0);
  const [entered, setEntered] = useState(false);
  const [isDraggingSheet, setIsDraggingSheet] = useState(false);
  const [isClosing, setIsClosing] = useState(false);
  const [likePressing, setLikePressing] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const dragStartRef = useRef<{ x: number; y: number; time: number } | null>(null);

  useEffect(() => {
    setLikePressing(false);
  }, [liked, track.id, mp3Skin]);

  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      requestAnimationFrame(() => setEntered(true));
    });
    return () => cancelAnimationFrame(raf);
  }, []);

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

  const layout = SKIN_LAYOUTS[mp3Skin as Mp3SkinId] ?? SKIN_LAYOUTS.walkman;
  const pal = SKIN_PALETTES[mp3Skin as Mp3SkinId] ?? SKIN_PALETTES.walkman;
  const cutoutId = useId();
  const artworkUrl = SKIN_ARTWORK[mp3Skin as Mp3SkinId] ?? SKIN_ARTWORK.walkman;
  const artworkLikedUrl = SKIN_ARTWORK_LIKED[mp3Skin as Mp3SkinId] ?? SKIN_ARTWORK_LIKED.walkman;
  const showLikedArtwork = likePressing ? !liked : liked;
  const contextRoute = resolveContextRoute(
    player?.contextUri,
    track,
    playlists,
    settings?.metadataProvider ?? "ytmusic",
  );

  const historyLen = player?.history.length ?? 0;
  const upcomingLen = (player?.nextInQueue.length ?? 0) + (player?.contextQueue.length ?? 0);
  const queueIndex = historyLen + 1;
  const queueTotal = historyLen + 1 + upcomingLen;

  const requestClose = (afterClose?: () => void) => {
    if (isClosing) return;
    setIsClosing(true);
    setIsDraggingSheet(false);
    setDragY(0);
    window.setTimeout(() => {
      onClose();
      afterClose?.();
    }, 260);
  };

  const applyVolumeStep = (delta: number) => {
    const next = Math.max(0, Math.min(100, volRef.current + delta));
    volRef.current = next;
    setVolOverlayPct(next);

    if (volHudTimerRef.current !== null) window.clearTimeout(volHudTimerRef.current);
    volHudTimerRef.current = window.setTimeout(() => {
      setVolOverlayPct(null);
    }, 1500);

    if (volSyncTimerRef.current !== null) return;
    volSyncTimerRef.current = window.setTimeout(() => {
      volSyncTimerRef.current = null;
      void api.setVolumeFast(volRef.current);
    }, 75);
  };

  const handleToggleShuffle = () => {
    void api.cycleShuffle().then((snap) => {
      setPlayerState(snap);
      showToast(
        snap.shuffleMode === "off"
          ? t("player.shuffleOffToast")
          : snap.shuffleMode === "smart_shuffle"
            ? t("player.shuffleRecsToast")
            : t("player.shuffleListToast"),
      );
    });
  };

  const handleTouchStart = (e: TouchEvent<HTMLDivElement>) => {
    if (isClosing) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".hw-oled-scrub-touch, .hw-wheel-hitbox")) return;
    const t = e.touches[0];
    if (!t) return;
    dragStartRef.current = { x: t.clientX, y: t.clientY, time: performance.now() };
  };

  const handleTouchMove = (e: TouchEvent<HTMLDivElement>) => {
    const st = dragStartRef.current;
    if (!st) return;
    const t = e.touches[0];
    if (!t) return;
    const dx = t.clientX - st.x;
    const dy = t.clientY - st.y;
    if (!isDraggingSheet) {
      if (dy > 10 && dy > Math.abs(dx) * 1.15) {
        setIsDraggingSheet(true);
      } else if (Math.abs(dx) > 16) {
        dragStartRef.current = null;
      }
      return;
    }
    if (dy > 0) {
      setDragY(dy);
    }
  };

  const handleTouchEnd = () => {
    const st = dragStartRef.current;
    dragStartRef.current = null;
    if (!isDraggingSheet) return;
    setIsDraggingSheet(false);
    const dt = Math.max(1, performance.now() - (st?.time ?? performance.now()));
    const velocity = dragY / dt;
    if (dragY > 110 || velocity > 0.52) {
      requestClose();
    } else {
      setDragY(0);
    }
  };

  const dismissProgress = isClosing ? 1 : !entered ? 1 : Math.min(1, dragY / 380);
  const backdropBlurPx = Math.max(0, Math.round(14 * (1 - dismissProgress)));
  const backdropAlpha = Math.max(0, 0.34 * (1 - dismissProgress));

  const stageStyle = {
    aspectRatio: `${layout.aspectRatio}`,
    "--dev-ratio": layout.aspectRatio,
    "--accent": pal.accent,
    "--on-accent": pal.onAccent,
    transform:
      !entered || isClosing
        ? "translateY(105vh) scale(0.96)"
        : dragY > 0
          ? `translateY(${dragY}px) scale(${1 - Math.min(0.06, dragY / 4000)})`
          : "translateY(0) scale(1)",
    transition: isDraggingSheet
      ? "none"
      : "transform 260ms cubic-bezier(0.22, 1, 0.36, 1)",
  } as CSSProperties;

  return (
    <div
      className="hw-overlay"
      role="dialog"
      aria-label={t("hw.aria")}
      data-closing={isClosing}
      style={{
        background: `rgba(6, 8, 12, ${backdropAlpha})`,
        backdropFilter: `blur(${backdropBlurPx}px) saturate(1.16)`,
        WebkitBackdropFilter: `blur(${backdropBlurPx}px) saturate(1.16)`,
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) requestClose();
      }}
      onTouchStart={handleTouchStart}
      onTouchMove={handleTouchMove}
      onTouchEnd={handleTouchEnd}
      onTouchCancel={handleTouchEnd}
    >
      <div
        className="hw-device-stage"
        data-skin={mp3Skin}
        style={stageStyle}
      >
        <svg width="0" height="0" aria-hidden="true" style={{ position: "absolute" }}>
          <defs>
            <clipPath id={cutoutId} clipPathUnits="objectBoundingBox">
              <path clipRule="evenodd" d={chassisCutout(layout.screen, layout.aspectRatio)} />
            </clipPath>
          </defs>
        </svg>
        <div className="hw-faceplate" style={{ clipPath: `url(#${cutoutId})` }}>
          <SkinImage
            src={artworkUrl}
            alt={t("hw.shellAlt", { skin: mp3Skin })}
            className="hw-device-artwork"
            draggable={false}
          />

          <SkinImage
            src={artworkLikedUrl}
            alt=""
            aria-hidden="true"
            className="hw-device-artwork hw-device-artwork-liked"
            data-visible={showLikedArtwork}
            draggable={false}
          />
        </div>

        <div className="hw-dial-light" style={pctStyle(layout.wheel)} aria-hidden="true" />

        {/* ESTILO hitbox over rendered top-right pill */}
        <button
          type="button"
          className="hw-sprite-btn pill"
          style={pctStyle(layout.estilo)}
          aria-label={t("hw.customizeAria")}
          onClick={() => {
            triggerHaptic(8);
            setSkinDrawerOpen(true);
          }}
        />

        {/* Display extends slightly under the shell to avoid fractional-pixel seams */}
        <div
          className="hw-screen-slot"
          style={{
            ...pctStyle(layout.screen),
            transform: "scale(1.008, 1.012)",
          }}
        >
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
            volume={player?.volume ?? 85}
            muted={player?.muted}
            volOverlayPct={volOverlayPct}
            onToggleShuffle={handleToggleShuffle}
            onSeek={onSeek}
            onOpenContext={
              contextRoute ? () => requestClose(() => navigate(contextRoute)) : undefined
            }
          />
        </div>

        {/* BACK circular button hitbox */}
        <button
          type="button"
          className="hw-sprite-btn circle"
          style={pctStyle(layout.back)}
          aria-label={t("hw.minimizeAria")}
          onClick={() => {
            triggerHaptic(8);
            requestClose();
          }}
        />

        {/* OPTION circular button hitbox */}
        <button
          type="button"
          className="hw-sprite-btn circle"
          style={pctStyle(layout.option)}
          aria-label={t("hw.optionsAria")}
          onClick={() => {
            triggerHaptic(8);
            setMenuOpen(true);
          }}
        />

        {/* Tactile Rotary Wheel + Center Play/Pause overlay */}
        <TactileWheel
          skin={mp3Skin}
          wheelLayout={layout.wheel}
          isPlaying={isPlaying}
          isLoading={isLoading}
          volume={player?.volume ?? 85}
          volOverlayPct={volOverlayPct}
          onPlayPause={() => void api.togglePlayPause().then(setPlayerState)}
          onNext={() => void api.nextTrack().then(setPlayerState)}
          onPrev={() => void api.previousTrack().then(setPlayerState)}
          onVolUp={() => applyVolumeStep(6)}
          onVolDown={() => applyVolumeStep(-6)}
          onRotateVolume={applyVolumeStep}
        />

        {/* Bottom 5 micro-key hitboxes */}
        <button
          type="button"
          className="hw-sprite-btn micro"
          style={pctStyle(layout.micro.home)}
          aria-label={t("hw.goHomeAria")}
          onClick={() => {
            triggerHaptic(8);
            requestClose(() => navigate({ page: "home" }));
          }}
        />

        <button
          type="button"
          className="hw-sprite-btn micro"
          style={pctStyle(layout.micro.lyrics)}
          data-active={history[historyIndex]?.page === "lyrics"}
          aria-label={t("player.viewLyrics")}
          onClick={() => {
            triggerHaptic(8);
            requestClose(() => navigate({ page: "lyrics" }));
          }}
        />

        <button
          type="button"
          className="hw-sprite-btn micro like"
          style={pctStyle(layout.micro.like)}
          aria-label={liked ? t("tracks.unlike") : t("tracks.like")}
          onPointerDown={() => setLikePressing(true)}
          onPointerUp={() => setLikePressing(false)}
          onPointerLeave={() => setLikePressing(false)}
          onPointerCancel={() => setLikePressing(false)}
          onClick={() => {
            triggerHaptic(10);
            onToggleLike();
          }}
        />

        <button
          type="button"
          className="hw-sprite-btn micro"
          style={pctStyle(layout.micro.scene)}
          aria-label={t("home.changeAtmosphere")}
          onClick={() => {
            triggerHaptic(8);
            setSceneDrawerOpen(true);
          }}
        />

        <button
          type="button"
          className="hw-sprite-btn micro"
          style={pctStyle(layout.micro.src)}
          aria-label={t("player.changeSourceAria")}
          onClick={() => {
            triggerHaptic(8);
            onSourcePicker();
          }}
        />
      </div>

      <TrackActionSheet
        track={track}
        open={menuOpen}
        onClose={() => setMenuOpen(false)}
        onOpenQueue={() => requestClose(() => setRightPanel("queue"))}
        onSourcePicker={onSourcePicker}
        onDismissPlayer={requestClose}
      />
    </div>
  );
}
