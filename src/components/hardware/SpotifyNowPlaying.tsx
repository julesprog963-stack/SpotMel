import { useEffect, useRef, useState, type CSSProperties, type TouchEvent } from "react";
import { createPortal } from "react-dom";
import {
  CheckCircle2,
  ChevronDown,
  Disc3,
  ExternalLink,
  Heart,
  Layers,
  ListMusic,
  Mic2,
  MoreHorizontal,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Share2,
  Shuffle,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  User,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { api, formatDuration, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { PlayerStateSnapshot, Track } from "../../types";
import { triggerHaptic } from "./HardwareButton";

export interface SpotifyNowPlayingProps {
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

function hashCoverTone(seed: string): [number, number, number] {
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  const presets: [number, number, number][] = [
    [98, 42, 34],
    [34, 62, 98],
    [42, 76, 62],
    [82, 46, 86],
    [96, 64, 30],
    [38, 54, 82],
  ];
  return presets[Math.abs(h) % presets.length];
}

export function SpotifyNowPlaying({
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
}: SpotifyNowPlayingProps) {
  const { t } = useT();
  const {
    downloads,
    setPlayerState,
    setRightPanel,
    setSceneDrawerOpen,
    setPlayerMode,
    setAddToPlaylistTrack,
    setShareTrack,
    navigate,
    showToast,
  } = useSpotMelStore();

  const [menuOpen, setMenuOpen] = useState(false);

  const [tintRgb, setTintRgb] = useState<[number, number, number]>(() =>
    hashCoverTone(track.id || track.title),
  );
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const [holdPosMs, setHoldPosMs] = useState<number | null>(null);
  const holdTimerRef = useRef<number | null>(null);
  const scrubRailRef = useRef<HTMLDivElement>(null);
  const scrubPointerId = useRef<number | null>(null);

  const volRailRef = useRef<HTMLDivElement>(null);
  const volPointerId = useRef<number | null>(null);
  const volSyncTimerRef = useRef<number | null>(null);
  const [localVol, setLocalVol] = useState<number>(player?.volume ?? 85);

  const [dragY, setDragY] = useState(0);
  const [entered, setEntered] = useState(false);
  const [isDraggingSheet, setIsDraggingSheet] = useState(false);
  const [isClosing, setIsClosing] = useState(false);
  const dragStartRef = useRef<{ x: number; y: number; time: number } | null>(null);

  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      requestAnimationFrame(() => setEntered(true));
    });
    return () => cancelAnimationFrame(raf);
  }, []);

  useEffect(() => {
    if (typeof player?.volume === "number" && volPointerId.current === null) {
      setLocalVol(player.volume);
    }
  }, [player?.volume]);

  useEffect(() => {
    setScrubMs(null);
    setHoldPosMs(null);
    const fallback = hashCoverTone(track.id || track.title);
    setTintRgb(fallback);

    if (!track.coverUrl) return;
    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled) return;
      try {
        const canvas = document.createElement("canvas");
        canvas.width = 12;
        canvas.height = 12;
        const ctx = canvas.getContext("2d");
        if (!ctx) return;
        ctx.drawImage(img, 0, 0, 12, 12);
        const data = ctx.getImageData(0, 0, 12, 12).data;
        let r = 0,
          g = 0,
          b = 0,
          n = 0;
        for (let i = 0; i < data.length; i += 4) {
          const lum = 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2];
          if (lum > 24 && lum < 225) {
            r += data[i];
            g += data[i + 1];
            b += data[i + 2];
            n++;
          }
        }
        if (n > 0) {
          const avgR = Math.round((r / n) * 0.72);
          const avgG = Math.round((g / n) * 0.72);
          const avgB = Math.round((b / n) * 0.72);
          setTintRgb([
            Math.max(24, Math.min(130, avgR)),
            Math.max(24, Math.min(130, avgG)),
            Math.max(28, Math.min(135, avgB)),
          ]);
        }
      } catch {
        // cross-origin canvas tainted; keep hash fallback cleanly
      }
    };
    img.src = track.coverUrl;
    return () => {
      cancelled = true;
    };
  }, [track.id, track.coverUrl, track.title]);

  useEffect(() => {
    return () => {
      if (holdTimerRef.current !== null) window.clearTimeout(holdTimerRef.current);
      if (volSyncTimerRef.current !== null) window.clearTimeout(volSyncTimerRef.current);
    };
  }, []);

  const requestClose = () => {
    if (isClosing) return;
    setIsClosing(true);
    setIsDraggingSheet(false);
    setDragY(0);
    window.setTimeout(() => {
      onClose();
    }, 260);
  };

  const handleTouchStart = (e: TouchEvent<HTMLDivElement>) => {
    if (isClosing) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".sp-scrub-touch, .sp-vol-touch, button, input")) return;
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
    if (dragY > 115 || velocity > 0.55) {
      requestClose();
    } else {
      setDragY(0);
    }
  };

  const safeDur = Math.max(durMs, 1);
  const clampedPos = Math.min(Math.max(0, scrubMs ?? holdPosMs ?? posMs), safeDur);
  const progressPct = Math.min(100, Math.max(0, (clampedPos / safeDur) * 100));
  const remainingMs = Math.max(0, safeDur - clampedPos);

  const clientXToMs = (clientX: number) => {
    const rail = scrubRailRef.current;
    if (!rail) return clampedPos;
    const rect = rail.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)));
    return Math.round(ratio * safeDur);
  };

  const commitSeek = (targetMs: number) => {
    setScrubMs(null);
    setHoldPosMs(targetMs);
    if (holdTimerRef.current !== null) window.clearTimeout(holdTimerRef.current);
    holdTimerRef.current = window.setTimeout(() => setHoldPosMs(null), 450);
    onSeek(targetMs);
  };

  const clientXToVol = (clientX: number) => {
    const rail = volRailRef.current;
    if (!rail) return localVol;
    const rect = rail.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)));
    return Math.round(ratio * 100);
  };

  const commitVolume = (nextVol: number) => {
    setLocalVol(nextVol);
    if (volSyncTimerRef.current !== null) return;
    volSyncTimerRef.current = window.setTimeout(() => {
      volSyncTimerRef.current = null;
      void api.setVolumeFast(nextVol);
    }, 65);
  };

  const shuffleMode = player?.shuffleMode ?? "off";
  const repeatMode = player?.repeatMode ?? "off";
  const isShuffleOn = shuffleMode !== "off";
  const isDownloaded = downloads.some(
    (d) =>
      d.status === "completed" &&
      (d.trackKey === trackKey(track) ||
        d.title.trim().toLowerCase() === track.title.trim().toLowerCase()),
  );

  const handleToggleShuffle = () => {
    triggerHaptic(8);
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

  const dismissProgress = isClosing ? 1 : !entered ? 1 : Math.min(1, dragY / 380);
  const backdropBlurPx = Math.max(0, Math.round(14 * (1 - dismissProgress)));
  const backdropAlpha = Math.max(0, 0.34 * (1 - dismissProgress));

  const sheetStyle = {
    background: `linear-gradient(180deg, rgba(${tintRgb[0]}, ${tintRgb[1]}, ${tintRgb[2]}, 0.94) 0%, rgba(16, 18, 24, 0.96) 62%, rgba(9, 11, 16, 0.98) 100%)`,
    transform:
      !entered || isClosing
        ? "translateY(105%)"
        : dragY > 0
          ? `translateY(${dragY}px)`
          : "translateY(0)",
    transition: isDraggingSheet ? "none" : "transform 260ms cubic-bezier(0.22, 1, 0.36, 1)",
  } as CSSProperties;

  return (
    <div
      className="hw-overlay sp-overlay"
      role="dialog"
      aria-label={t("sp.aria")}
      data-closing={isClosing}
      style={{
        background: `rgba(6, 8, 12, ${backdropAlpha})`,
        backdropFilter: `blur(${backdropBlurPx}px) saturate(1.15)`,
        WebkitBackdropFilter: `blur(${backdropBlurPx}px) saturate(1.15)`,
      }}
      onTouchStart={handleTouchStart}
      onTouchMove={handleTouchMove}
      onTouchEnd={handleTouchEnd}
      onTouchCancel={handleTouchEnd}
    >
      <div className="sp-sheet" style={sheetStyle}>
        <div className="sp-grab-pill" onClick={requestClose} aria-hidden="true" />

        <header className="sp-header">
          <button
            type="button"
            className="sp-icon-btn"
            aria-label={t("hw.minimizeAria")}
            onClick={() => {
              triggerHaptic(8);
              requestClose();
            }}
          >
            <ChevronDown size={24} />
          </button>

          <div className="sp-context">
            <span>{t("sp.playingFrom")}</span>
            <strong>{player?.contextLabel || track.album?.name || "SpotMel"}</strong>
          </div>

          <div className="sp-header-actions">
            <button
              type="button"
              className="sp-mode-pill"
              aria-label={t("sp.switchToMp3")}
              onClick={() => {
                triggerHaptic(8);
                setPlayerMode("mp3");
                showToast(t("sp.mp3ActiveToast"));
              }}
            >
              <Layers size={13} />
              <span>MP3</span>
            </button>
            <button
              type="button"
              className="sp-icon-btn"
              aria-label={t("sp.audioOptions")}
              onClick={() => {
                triggerHaptic(8);
                setMenuOpen(true);
              }}
            >
              <MoreHorizontal size={22} />
            </button>
          </div>
        </header>

        <div className="sp-cover-stage">
          {track.coverUrl ? (
            <img src={track.coverUrl} alt={track.title} className="sp-cover-img" />
          ) : (
            <div className="sp-cover-img fallback">
              <Disc3 size={68} />
            </div>
          )}
        </div>

        <div className="sp-meta-row">
          <div className="sp-meta-txt">
            <h2>{track.title}</h2>
            <p>{track.artists.map((a) => a.name).join(", ") || t("hw.unknownArtist")}</p>
            {isDownloaded && (
              <span className="sp-offline-badge">
                <CheckCircle2 size={12} /> {t("sp.downloaded")}
              </span>
            )}
          </div>
          <button
            type="button"
            className="sp-like-btn"
            data-liked={liked}
            aria-label={liked ? t("tracks.unlike") : t("tracks.like")}
            onClick={() => {
              triggerHaptic(10);
              onToggleLike();
            }}
          >
            <Heart size={24} fill={liked ? "currentColor" : "none"} />
          </button>
        </div>

        <div className="sp-scrub-wrap" data-scrubbing={scrubMs !== null}>
          <div
            ref={scrubRailRef}
            className="sp-scrub-touch"
            role="slider"
            tabIndex={0}
            aria-label={t("player.progressAria")}
            aria-valuemin={0}
            aria-valuemax={safeDur}
            aria-valuenow={clampedPos}
            onPointerDown={(e) => {
              e.preventDefault();
              scrubPointerId.current = e.pointerId;
              e.currentTarget.setPointerCapture(e.pointerId);
              triggerHaptic(6);
              setScrubMs(clientXToMs(e.clientX));
            }}
            onPointerMove={(e) => {
              if (scrubPointerId.current !== e.pointerId) return;
              setScrubMs(clientXToMs(e.clientX));
            }}
            onPointerUp={(e) => {
              if (scrubPointerId.current !== e.pointerId) return;
              scrubPointerId.current = null;
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                e.currentTarget.releasePointerCapture(e.pointerId);
              }
              triggerHaptic(8);
              commitSeek(clientXToMs(e.clientX));
            }}
            onPointerCancel={(e) => {
              if (scrubPointerId.current !== e.pointerId) return;
              scrubPointerId.current = null;
              setScrubMs(null);
            }}
          >
            <div className="sp-scrub-rail">
              <div className="sp-scrub-fill" style={{ width: `${progressPct}%` }} />
              <span className="sp-scrub-thumb" style={{ left: `${progressPct}%` }} />
            </div>
          </div>
          <div className="sp-times tabular-num">
            <span>{formatDuration(clampedPos)}</span>
            <span>-{formatDuration(remainingMs)}</span>
          </div>
        </div>

        <div className="sp-transport">
          <button
            type="button"
            className="sp-ctrl-btn sp-shuffle-btn"
            data-active={isShuffleOn}
            data-smart={shuffleMode === "smart_shuffle"}
            aria-label={
              shuffleMode === "smart_shuffle"
                ? t("player.shuffleRecsToast")
                : isShuffleOn
                  ? t("player.shuffleListToast")
                  : t("player.shuffleOffToast")
            }
            onClick={handleToggleShuffle}
          >
            {shuffleMode === "smart_shuffle" ? <Sparkles size={22} /> : <Shuffle size={22} />}
            {shuffleMode === "smart_shuffle" && <span className="sp-recs-tag">{t("hw.shuffleLabelRecs")}</span>}
            {isShuffleOn && <span className="sp-active-dot" />}
          </button>

          <button
            type="button"
            className="sp-ctrl-btn primary"
            aria-label={t("player.prev")}
            onClick={() => {
              triggerHaptic(10);
              void api.previousTrack().then(setPlayerState);
            }}
          >
            <SkipBack size={30} fill="currentColor" />
          </button>

          <button
            type="button"
            className="sp-play-btn"
            aria-label={isPlaying ? t("player.pause") : t("player.play")}
            onClick={() => {
              triggerHaptic(14);
              void api.togglePlayPause().then(setPlayerState);
            }}
          >
            {isLoading ? (
              <span className="spinner-xs dark" aria-hidden="true" />
            ) : isPlaying ? (
              <Pause size={28} fill="currentColor" />
            ) : (
              <Play size={28} fill="currentColor" style={{ marginLeft: 3 }} />
            )}
          </button>

          <button
            type="button"
            className="sp-ctrl-btn primary"
            aria-label={t("player.next")}
            onClick={() => {
              triggerHaptic(10);
              void api.nextTrack().then(setPlayerState);
            }}
          >
            <SkipForward size={30} fill="currentColor" />
          </button>

          <button
            type="button"
            className="sp-ctrl-btn"
            data-active={repeatMode !== "off"}
            aria-label={t("player.repeat")}
            onClick={() => {
              triggerHaptic(8);
              void api.cycleRepeat().then(setPlayerState);
            }}
          >
            {repeatMode === "track" ? <Repeat1 size={22} /> : <Repeat size={22} />}
            {repeatMode !== "off" && <span className="sp-active-dot" />}
          </button>
        </div>

        <div className="sp-vol-row">
          <button
            type="button"
            className="sp-vol-mute-btn"
            aria-label={player?.muted ? t("player.unmute") : t("player.mute")}
            onClick={() => void api.toggleMute().then(setPlayerState)}
          >
            {player?.muted || localVol === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />}
          </button>
          <div
            ref={volRailRef}
            className="sp-vol-touch"
            role="slider"
            tabIndex={0}
            aria-label={t("player.volume")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={localVol}
            onPointerDown={(e) => {
              e.preventDefault();
              volPointerId.current = e.pointerId;
              e.currentTarget.setPointerCapture(e.pointerId);
              commitVolume(clientXToVol(e.clientX));
            }}
            onPointerMove={(e) => {
              if (volPointerId.current !== e.pointerId) return;
              commitVolume(clientXToVol(e.clientX));
            }}
            onPointerUp={(e) => {
              if (volPointerId.current !== e.pointerId) return;
              volPointerId.current = null;
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                e.currentTarget.releasePointerCapture(e.pointerId);
              }
            }}
            onPointerCancel={() => {
              volPointerId.current = null;
            }}
          >
            <div className="sp-vol-rail">
              <div className="sp-vol-fill" style={{ width: `${player?.muted ? 0 : localVol}%` }} />
            </div>
          </div>
          <span className="sp-vol-pct tabular-num">{player?.muted ? 0 : localVol}%</span>
        </div>

        <footer className="sp-footer-actions">
          <button
            type="button"
            className="sp-util-btn"
            onClick={() => {
              triggerHaptic(8);
              onSourcePicker();
            }}
          >
            <SlidersHorizontal size={18} />
            <span>{t("sp.source")}</span>
          </button>
          <button
            type="button"
            className="sp-util-btn"
            onClick={() => {
              triggerHaptic(8);
              requestClose();
              navigate({ page: "lyrics" });
            }}
          >
            <Mic2 size={18} />
            <span>{t("sp.lyrics")}</span>
          </button>
          <button
            type="button"
            className="sp-util-btn"
            onClick={() => {
              triggerHaptic(8);
              setSceneDrawerOpen(true);
            }}
          >
            <Sparkles size={18} />
            <span>{t("sp.atmosphere")}</span>
          </button>
          <button
            type="button"
            className="sp-util-btn"
            onClick={() => {
              triggerHaptic(8);
              requestClose();
              setRightPanel("queue");
            }}
          >
            <ListMusic size={18} />
            <span>{t("sp.queue")}</span>
          </button>
        </footer>
      </div>

      {menuOpen &&
        createPortal(
          <div
            className="track-sheet-backdrop"
            role="presentation"
            onClick={() => setMenuOpen(false)}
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
                  <span>{track.artists.map((a) => a.name).join(", ") || t("hw.unknownArtist")}</span>
                </div>
                <button
                  type="button"
                  className="icon-btn-sm"
                  aria-label={t("tracks.closeMenu")}
                  onClick={() => setMenuOpen(false)}
                >
                  <X size={18} />
                </button>
              </div>
              <div className="track-sheet-actions" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    setShareTrack(track);
                  }}
                >
                  <Share2 size={18} /> {t("tracks.shareTrack")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    showToast(t("ext.openingSpotify"));
                    void api.openTrackInSpotify(track).catch(() => {
                      showToast(t("ext.spotifyErr"));
                    });
                  }}
                >
                  <ExternalLink size={18} /> {t("tracks.openInSpotify")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    onSourcePicker();
                  }}
                >
                  <SlidersHorizontal size={18} /> {t("tracks.changeSource")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    setAddToPlaylistTrack(track);
                  }}
                >
                  <Sparkles size={18} /> {t("tracks.addToPlaylist")}
                </button>
                {track.album?.id && (
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setMenuOpen(false);
                      requestClose();
                      navigate({
                        page: "album",
                        provider: track.provider,
                        id: track.album!.id,
                      });
                    }}
                  >
                    <Disc3 size={18} /> {t("tracks.goToAlbum")}
                  </button>
                )}
                {(track.artists[0]?.id || track.artists[0]?.name) && (
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setMenuOpen(false);
                      requestClose();
                      navigate({
                        page: "artist",
                        provider: track.provider,
                        id: track.artists[0].id || track.artists[0].name,
                      });
                    }}
                  >
                    <User size={18} /> {t("tracks.goToArtist")}
                  </button>
                )}
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
