import { useRef, useState, type CSSProperties, type DragEvent, type TouchEvent } from "react";
import {
  Disc3,
  Heart,
  ListMusic,
  Mic2,
  Moon,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  VolumeX,
} from "lucide-react";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type { Track } from "../types";
import { HardwareChassis } from "./hardware/HardwareChassis";
import { SpotifyNowPlaying } from "./hardware/SpotifyNowPlaying";

export function PlayerBar() {
  const {
    player,
    setPlayerState,
    likedKeys,
    toggleLike,
    rightPanel,
    toggleRightPanel,
    setRightPanel,
    navigate,
    openSourcePicker,
    dragPayload,
    setDragPayload,
    mobileNowPlayingOpen,
    setMobileNowPlayingOpen,
    playerMode,
    showToast,
  } = useSpotMelStore();

  const [sleepOpen, setSleepOpen] = useState(false);
  const [queueDropHover, setQueueDropHover] = useState(false);
  const longDragTimer = useRef<number | null>(null);
  const swipeTouchStart = useRef<{ x: number; y: number } | null>(null);
  const [miniDragY, setMiniDragY] = useState(0);

  const track = player?.currentTrack ?? null;
  const isPlaying = player?.status === "playing";
  const isLoading = player?.status === "loading";
  const posMs = player?.positionMs ?? 0;
  const durMs = Math.max(player?.durationMs || track?.durationMs || 0, 1);
  const progressPct = Math.min(100, Math.max(0, (posMs / durMs) * 100));
  const volume = player?.muted ? 0 : (player?.volume ?? 85);
  const liked = track ? likedKeys.has(trackKey(track)) : false;

  const clearLongDrag = () => {
    if (longDragTimer.current !== null) {
      window.clearTimeout(longDragTimer.current);
      longDragTimer.current = null;
    }
  };

  const handleQueueDragOver = (e: DragEvent) => {
    e.preventDefault();
    setQueueDropHover(true);
    if (longDragTimer.current === null) {
      longDragTimer.current = window.setTimeout(() => {
        setRightPanel("queue");
      }, 420);
    }
  };

  const handleQueueDrop = async (e: DragEvent) => {
    e.preventDefault();
    clearLongDrag();
    setQueueDropHover(false);
    let tracks: Track[] = dragPayload?.tracks ?? [];
    if (!tracks.length) {
      try {
        const raw = e.dataTransfer.getData("application/x-spotmel-tracks");
        if (raw) tracks = JSON.parse(raw) as Track[];
      } catch {
        // ignore
      }
    }
    setDragPayload(null);
    if (!tracks.length) return;
    const snap = await api.addToQueue(tracks);
    setPlayerState(snap);
    setRightPanel("queue");
    showToast(`Añadida(s) ${tracks.length} canción(es) a la cola`);
  };

  const handleCycleShuffle = async () => {
    const snap = await api.cycleShuffle();
    setPlayerState(snap);
    const label =
      snap.shuffleMode === "smart_shuffle"
        ? "Aleatorio inteligente (con recomendaciones)"
        : snap.shuffleMode === "fewer_repeats"
          ? "Aleatorio (menos repeticiones)"
          : snap.shuffleMode === "classic"
            ? "Aleatorio clásico"
            : "Aleatorio desactivado";
    showToast(label);
  };

  const handleCycleRepeat = async () => {
    const snap = await api.cycleRepeat();
    setPlayerState(snap);
  };

  const handleSeek = (val: number) => {
    void api.seekTrack(val).then(setPlayerState);
  };

  const handleVolume = (val: number) => {
    void api.setVolume(val).then(setPlayerState);
  };

  const handleMiniTouchStart = (e: TouchEvent) => {
    const t = e.touches[0];
    if (t) swipeTouchStart.current = { x: t.clientX, y: t.clientY };
  };

  const handleMiniTouchMove = (e: TouchEvent) => {
    const start = swipeTouchStart.current;
    if (!start) return;
    const t = e.touches[0];
    if (!t) return;
    const dx = t.clientX - start.x;
    const dy = t.clientY - start.y;
    if (dy < -8 && Math.abs(dy) > Math.abs(dx)) {
      setMiniDragY(Math.max(-36, dy * 0.45));
    }
  };

  const handleMiniTouchEnd = (e: TouchEvent) => {
    const start = swipeTouchStart.current;
    swipeTouchStart.current = null;
    setMiniDragY(0);
    if (!start) return;
    const t = e.changedTouches[0];
    if (!t) return;
    const dx = t.clientX - start.x;
    const dy = t.clientY - start.y;
    if (dy < -36 && Math.abs(dy) > Math.abs(dx)) {
      setMobileNowPlayingOpen(true);
      return;
    }
    if (Math.abs(dx) > 56 && Math.abs(dy) < 40) {
      if (dx < 0) {
        void api.nextTrack().then(setPlayerState);
      } else {
        void api.previousTrack().then(setPlayerState);
      }
    }
  };

  const shuffleActive = player && player.shuffleMode !== "off";
  const repeatMode = player?.repeatMode ?? "off";

  return (
    <>
      <footer className="player-bar" aria-label="Controles de reproducción">
        {/* Desktop left track summary */}
        <div className="player-left">
          {track ? (
            <>
              <button
                type="button"
                className="player-art-btn"
                onClick={() => toggleRightPanel("nowPlaying")}
                title="Abrir vista En reproducción"
              >
                {track.coverUrl ? (
                  <img src={track.coverUrl} alt="" className="player-art" />
                ) : (
                  <span className="player-art fallback">
                    <Disc3 size={22} />
                  </span>
                )}
              </button>
              <div className="player-track-meta">
                <button
                  type="button"
                  className="player-title-btn"
                  onClick={() => toggleRightPanel("nowPlaying")}
                >
                  {track.title}
                </button>
                <div className="player-artist-line">
                  {track.artists.map((a, idx) => (
                    <span key={`${a.id || a.name}-${idx}`}>
                      {idx > 0 && ", "}
                      {a.id ? (
                        <button
                          type="button"
                          className="inline-link"
                          onClick={() =>
                            navigate({ page: "artist", provider: track.provider, id: a.id })
                          }
                        >
                          {a.name}
                        </button>
                      ) : (
                        a.name
                      )}
                    </span>
                  ))}
                </div>
              </div>
              <button
                type="button"
                className="icon-btn-sm"
                data-liked={liked}
                aria-label={liked ? "Quitar Me gusta" : "Dar Me gusta"}
                onClick={() => void toggleLike(track)}
              >
                <Heart size={16} fill={liked ? "currentColor" : "none"} />
              </button>
            </>
          ) : (
            <div className="player-idle-hint">
              <Disc3 size={18} />
              <span>Elige cualquier canción para empezar</span>
            </div>
          )}
        </div>

        {/* Desktop center transport + seek */}
        <div className="player-center">
          <div className="transport-buttons">
            <button
              type="button"
              className="icon-btn-sm"
              data-active={shuffleActive}
              aria-label="Modo aleatorio"
              title={
                player?.shuffleMode === "smart_shuffle"
                  ? "Aleatorio inteligente"
                  : player?.shuffleMode === "fewer_repeats"
                    ? "Aleatorio (menos repeticiones)"
                    : "Aleatorio"
              }
              onClick={() => void handleCycleShuffle()}
            >
              {player?.shuffleMode === "smart_shuffle" ? (
                <Sparkles size={17} />
              ) : (
                <Shuffle size={17} />
              )}
            </button>

            <button
              type="button"
              className="icon-btn-sm"
              aria-label="Canción anterior"
              onClick={() => void api.previousTrack().then(setPlayerState)}
            >
              <SkipBack size={19} />
            </button>

            <button
              type="button"
              className="play-main-btn"
              aria-label={isPlaying ? "Pausar" : "Reproducir"}
              onClick={() => void api.togglePlayPause().then(setPlayerState)}
            >
              {isLoading ? (
                <span className="spinner-xs" aria-hidden="true" />
              ) : isPlaying ? (
                <Pause size={19} fill="currentColor" />
              ) : (
                <Play size={19} fill="currentColor" />
              )}
            </button>

            <button
              type="button"
              className="icon-btn-sm"
              aria-label="Siguiente canción"
              onClick={() => void api.nextTrack().then(setPlayerState)}
            >
              <SkipForward size={19} />
            </button>

            <button
              type="button"
              className="icon-btn-sm"
              data-active={repeatMode !== "off"}
              aria-label="Modo repetir"
              title={`Repetir: ${repeatMode}`}
              onClick={() => void handleCycleRepeat()}
            >
              {repeatMode === "track" ? <Repeat1 size={17} /> : <Repeat size={17} />}
            </button>
          </div>

          <div className="seek-row">
            <span className="time-code">{formatDuration(posMs)}</span>
            <input
              type="range"
              className="spotmel-slider"
              min={0}
              max={durMs}
              value={Math.min(posMs, durMs)}
              aria-label="Progreso de reproducción"
              style={{ "--slider-progress": `${progressPct}%` } as CSSProperties}
              onChange={(e) => handleSeek(Number(e.target.value))}
            />
            <span className="time-code">{formatDuration(durMs)}</span>
          </div>
        </div>

        {/* Desktop right tools */}
        <div className="player-right">
          {track && (
            <button
              type="button"
              className="icon-btn-sm"
              title="Cambiar fuente de audio (YouTube)"
              aria-label="Cambiar fuente de audio"
              onClick={() => void openSourcePicker(track)}
            >
              <SlidersHorizontal size={16} />
            </button>
          )}

          <button
            type="button"
            className="icon-btn-sm"
            aria-label="Ver letra"
            title="Letra sincronizada"
            onClick={() => navigate({ page: "lyrics" })}
          >
            <Mic2 size={16} />
          </button>

          <button
            type="button"
            className="icon-btn-sm drop-target"
            data-active={rightPanel === "queue"}
            data-drop-active={queueDropHover}
            aria-label="Cola de reproducción"
            title="Cola (también puedes arrastrar canciones aquí)"
            onClick={() => toggleRightPanel("queue")}
            onDragOver={handleQueueDragOver}
            onDragLeave={() => {
              clearLongDrag();
              setQueueDropHover(false);
            }}
            onDrop={(e) => void handleQueueDrop(e)}
          >
            <ListMusic size={17} />
          </button>

          <div className="menu-anchor">
            <button
              type="button"
              className="icon-btn-sm"
              aria-label="Temporizador de apagado"
              title="Temporizador"
              onClick={() => setSleepOpen((v) => !v)}
            >
              <Moon size={16} />
            </button>
            {sleepOpen && (
              <div className="context-popover up" role="menu">
                <button
                  type="button"
                  onClick={() => {
                    setSleepOpen(false);
                    void api.setSleepTimer(15, false);
                    showToast("Temporizador: 15 minutos");
                  }}
                >
                  15 minutos
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSleepOpen(false);
                    void api.setSleepTimer(30, false);
                    showToast("Temporizador: 30 minutos");
                  }}
                >
                  30 minutos
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSleepOpen(false);
                    void api.setSleepTimer(60, false);
                    showToast("Temporizador: 1 hora");
                  }}
                >
                  1 hora
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSleepOpen(false);
                    void api.setSleepTimer(null, true);
                    showToast("Se pausará al terminar esta canción");
                  }}
                >
                  Al terminar la canción
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSleepOpen(false);
                    void api.setSleepTimer(null, false);
                    showToast("Temporizador cancelado");
                  }}
                >
                  Desactivar
                </button>
              </div>
            )}
          </div>

          <div className="volume-wrap">
            <button
              type="button"
              className="icon-btn-sm"
              aria-label={player?.muted ? "Activar sonido" : "Silenciar"}
              onClick={() => void api.toggleMute().then(setPlayerState)}
            >
              {volume === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />}
            </button>
            <input
              type="range"
              className="spotmel-slider volume-slider"
              min={0}
              max={100}
              value={volume}
              aria-label="Volumen"
              style={{ "--slider-progress": `${volume}%` } as CSSProperties}
              onChange={(e) => handleVolume(Number(e.target.value))}
            />
          </div>
        </div>
      </footer>

      {/* Mobile sticky mini-player */}
      {track && (
        <div
          className="mobile-mini-player"
          style={
            miniDragY < 0
              ? { transform: `translateY(${miniDragY}px)`, transition: "none" }
              : undefined
          }
          onTouchStart={handleMiniTouchStart}
          onTouchMove={handleMiniTouchMove}
          onTouchEnd={handleMiniTouchEnd}
          onTouchCancel={handleMiniTouchEnd}
        >
          <button
            type="button"
            className="mobile-mini-main"
            onClick={() => setMobileNowPlayingOpen(true)}
          >
            {track.coverUrl ? (
              <img src={track.coverUrl} alt="" className="mobile-mini-art" />
            ) : (
              <span className="mobile-mini-art fallback">
                <Disc3 size={18} />
              </span>
            )}
            <span className="mobile-mini-meta">
              <strong>{track.title}</strong>
              <span>{track.artists.map((a) => a.name).join(", ")}</span>
            </span>
          </button>

          <button
            type="button"
            className="icon-btn-sm"
            data-liked={liked}
            aria-label="Me gusta"
            onClick={() => void toggleLike(track)}
          >
            <Heart size={18} fill={liked ? "currentColor" : "none"} />
          </button>

          <button
            type="button"
            className="icon-btn-sm"
            aria-label={isPlaying ? "Pausar" : "Reproducir"}
            onClick={() => void api.togglePlayPause().then(setPlayerState)}
          >
            {isPlaying ? <Pause size={20} fill="currentColor" /> : <Play size={20} fill="currentColor" />}
          </button>

          <div className="mobile-mini-progress" style={{ width: `${progressPct}%` }} />
        </div>
      )}

      {/* Mobile Now Playing: Retro Hardware MP3 OR Spotify Normal */}
      {mobileNowPlayingOpen && track && (
        playerMode === "spotify" ? (
          <SpotifyNowPlaying
            track={track}
            player={player}
            isPlaying={isPlaying}
            isLoading={isLoading}
            posMs={posMs}
            durMs={durMs}
            liked={liked}
            onClose={() => setMobileNowPlayingOpen(false)}
            onSeek={handleSeek}
            onToggleLike={() => void toggleLike(track)}
            onSourcePicker={() => void openSourcePicker(track)}
          />
        ) : (
          <HardwareChassis
            track={track}
            player={player}
            isPlaying={isPlaying}
            isLoading={isLoading}
            posMs={posMs}
            durMs={durMs}
            liked={liked}
            onClose={() => setMobileNowPlayingOpen(false)}
            onSeek={handleSeek}
            onToggleLike={() => void toggleLike(track)}
            onSourcePicker={() => void openSourcePicker(track)}
          />
        )
      )}
    </>
  );
}
