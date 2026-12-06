import { useRef, useState, type DragEvent, type TouchEvent } from "react";
import {
  ArrowDown,
  Disc3,
  Download,
  Heart,
  ListEnd,
  ListPlus,
  MoreVertical,
  Pause,
  Play,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  User,
} from "lucide-react";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type { Track } from "../types";

interface TrackListProps {
  tracks: Track[];
  contextLabel?: string;
  contextUri?: string;
  showAlbum?: boolean;
  hideHeader?: boolean;
}

export function TrackList({
  tracks,
  contextLabel,
  contextUri,
  showAlbum = true,
  hideHeader = false,
}: TrackListProps) {
  const {
    player,
    likedKeys,
    downloads,
    toggleLike,
    navigate,
    openSourcePicker,
    setAddToPlaylistTrack,
    setDragPayload,
    setPlayerState,
    refreshDownloads,
    showToast,
  } = useSpotMelStore();

  const [menuTrackKey, setMenuTrackKey] = useState<string | null>(null);
  const [swipeOffsets, setSwipeOffsets] = useState<Record<string, number>>({});
  const touchStartRef = useRef<{ x: number; y: number; key: string } | null>(null);

  const downloadMap = new Map(downloads.map((d) => [d.trackKey, d]));
  const currentKey = player?.currentTrack ? trackKey(player.currentTrack) : null;
  const isPlaying = player?.status === "playing";

  const handlePlayRow = async (index: number, track: Track) => {
    const key = trackKey(track);
    if (currentKey === key) {
      const snap = await api.togglePlayPause();
      setPlayerState(snap);
      return;
    }
    const snap = await api.playContext(tracks, index, contextLabel, contextUri);
    setPlayerState(snap);
  };

  const handleDragStart = (e: DragEvent, track: Track) => {
    const payload = [track];
    setDragPayload({ kind: "tracks", tracks: payload });
    e.dataTransfer.effectAllowed = "copyMove";
    e.dataTransfer.setData("application/x-spotmel-tracks", JSON.stringify(payload));
    e.dataTransfer.setData("text/plain", `${track.title} - ${track.artists.map((a) => a.name).join(", ")}`);
  };

  const handleTouchStart = (e: TouchEvent, key: string) => {
    const t = e.touches[0];
    if (!t) return;
    touchStartRef.current = { x: t.clientX, y: t.clientY, key };
  };

  const handleTouchMove = (e: TouchEvent, key: string) => {
    const start = touchStartRef.current;
    if (!start || start.key !== key) return;
    const t = e.touches[0];
    if (!t) return;
    const dx = t.clientX - start.x;
    const dy = Math.abs(t.clientY - start.y);
    if (dx > 12 && dy < 32) {
      setSwipeOffsets((prev) => ({ ...prev, [key]: Math.min(dx, 82) }));
    }
  };

  const handleTouchEnd = async (track: Track, key: string) => {
    const offset = swipeOffsets[key] ?? 0;
    touchStartRef.current = null;
    setSwipeOffsets((prev) => {
      const next = { ...prev };
      delete next[key];
      return next;
    });
    if (offset >= 54) {
      const snap = await api.addToQueue([track]);
      setPlayerState(snap);
      showToast(`Añadida a la cola: ${track.title}`);
    }
  };

  if (tracks.length === 0) {
    return (
      <div className="empty-state">
        <p>No hay canciones para mostrar aquí.</p>
      </div>
    );
  }

  return (
    <div className="track-list" role="list">
      {!hideHeader && (
        <div className="track-list-header" aria-hidden="true">
          <span>#</span>
          <span>Título</span>
          {showAlbum && <span className="hide-mobile">Álbum</span>}
          <span className="track-col-actions">Acciones</span>
          <span className="track-col-duration">Duración</span>
        </div>
      )}

      {tracks.map((track, idx) => {
        const key = `${trackKey(track)}:${idx}`;
        const tKey = trackKey(track);
        const active = currentKey === tKey;
        const liked = likedKeys.has(tKey);
        const dl = downloadMap.get(tKey);
        const isDownloaded = dl?.status === "completed";
        const isDownloading = dl?.status === "downloading" || dl?.status === "waiting";
        const swipeX = swipeOffsets[key] ?? 0;

        return (
          <div key={key} role="listitem" className="track-row-wrap">
            {swipeX > 8 && (
              <div className="swipe-queue-hint" aria-hidden="true">
                <ListPlus size={18} />
                <span>A la cola</span>
              </div>
            )}
            <div
              className="track-row"
              data-active={active}
              data-show-album={showAlbum}
              style={swipeX > 0 ? { transform: `translateX(${swipeX}px)` } : undefined}
              draggable
              onDragStart={(e) => handleDragStart(e, track)}
              onDragEnd={() => setDragPayload(null)}
              onTouchStart={(e) => handleTouchStart(e, key)}
              onTouchMove={(e) => handleTouchMove(e, key)}
              onTouchEnd={() => void handleTouchEnd(track, key)}
              onDoubleClick={() => void handlePlayRow(idx, track)}
            >
              <button
                type="button"
                className="track-num-btn hide-mobile"
                aria-label={active && isPlaying ? `Pausar ${track.title}` : `Reproducir ${track.title}`}
                onClick={() => void handlePlayRow(idx, track)}
              >
                {active && isPlaying ? (
                  <Pause size={15} className="track-active-icon" />
                ) : active ? (
                  <Play size={15} className="track-active-icon" />
                ) : (
                  <>
                    <span className="track-index">{idx + 1}</span>
                    <Play size={15} className="track-hover-play" />
                  </>
                )}
              </button>

              <div className="track-main" onClick={() => void handlePlayRow(idx, track)}>
                {track.coverUrl ? (
                  <img src={track.coverUrl} alt="" className="track-cover" loading="lazy" />
                ) : (
                  <span className="track-cover track-cover-fallback">
                    <Disc3 size={16} />
                  </span>
                )}
                <div className="track-title-col">
                  <div className="track-title-line">
                    <span className="track-title">{track.title}</span>
                  </div>
                  <div className="track-subline">
                    {isDownloaded && (
                      <span
                        className="downloaded-badge-circle"
                        title="Descargada para uso offline"
                        aria-label="Descargada"
                      >
                        <ArrowDown size={10} strokeWidth={3} />
                      </span>
                    )}
                    {isDownloading && (
                      <span className="dl-progress-badge" title="Descargando...">
                        {Math.round((dl?.progress ?? 0) * 100)}%
                      </span>
                    )}
                    {track.explicit && <span className="explicit-tag">E</span>}
                    <div className="track-artists">
                      {track.artists.map((artist, aIdx) => (
                        <span key={`${artist.id || artist.name}-${aIdx}`}>
                          {aIdx > 0 && ", "}
                          {artist.id ? (
                            <button
                              type="button"
                              className="inline-link"
                              onClick={(ev) => {
                                ev.stopPropagation();
                                navigate({
                                  page: "artist",
                                  provider: track.provider,
                                  id: artist.id,
                                });
                              }}
                            >
                              {artist.name}
                            </button>
                          ) : (
                            <span>{artist.name}</span>
                          )}
                        </span>
                      ))}
                    </div>
                  </div>
                </div>
              </div>

              {showAlbum && (
                <div className="track-album hide-mobile">
                  {track.album?.id ? (
                    <button
                      type="button"
                      className="inline-link"
                      onClick={() =>
                        navigate({
                          page: "album",
                          provider: track.provider,
                          id: track.album!.id,
                        })
                      }
                    >
                      {track.album.name}
                    </button>
                  ) : (
                    <span>{track.album?.name ?? ""}</span>
                  )}
                </div>
              )}

              <div className="track-actions">
                <button
                  type="button"
                  className="icon-btn-sm"
                  data-liked={liked}
                  aria-label={liked ? "Quitar Me gusta" : "Dar Me gusta"}
                  onClick={() => void toggleLike(track)}
                  title={liked ? "Quitar de Tus me gusta" : "Guardar en Tus me gusta"}
                >
                  <Heart size={16} fill={liked ? "currentColor" : "none"} />
                </button>

                <div className="menu-anchor">
                  <button
                    type="button"
                    className="icon-btn-sm"
                    aria-label={`Opciones para ${track.title}`}
                    aria-expanded={menuTrackKey === key}
                    onClick={() => setMenuTrackKey(menuTrackKey === key ? null : key)}
                  >
                    <MoreVertical size={17} />
                  </button>

                  {menuTrackKey === key && (
                    <div
                      className="context-popover"
                      role="menu"
                      onMouseLeave={() => setMenuTrackKey(null)}
                    >
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuTrackKey(null);
                          void api.playNext([track]).then((snap) => {
                            setPlayerState(snap);
                            showToast(`Se reproducirá después: ${track.title}`);
                          });
                        }}
                      >
                        <ListEnd size={15} /> Reproducir después
                      </button>
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuTrackKey(null);
                          void api.addToQueue([track]).then((snap) => {
                            setPlayerState(snap);
                            showToast(`Añadida a la cola: ${track.title}`);
                          });
                        }}
                      >
                        <ListPlus size={15} /> Añadir a la cola
                      </button>
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuTrackKey(null);
                          setAddToPlaylistTrack(track);
                        }}
                      >
                        <Sparkles size={15} /> Añadir a playlist
                      </button>
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuTrackKey(null);
                          void openSourcePicker(track);
                        }}
                      >
                        <SlidersHorizontal size={15} /> Cambiar fuente YouTube
                      </button>
                      {isDownloaded ? (
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setMenuTrackKey(null);
                            void api.deleteDownload(tKey).then(() => {
                              void refreshDownloads();
                              showToast(`Descarga eliminada: ${track.title}`);
                            });
                          }}
                        >
                          <Trash2 size={15} /> Quitar descarga
                        </button>
                      ) : (
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setMenuTrackKey(null);
                            void api.downloadTracks([track]).then(() =>
                              showToast(`Descargando: ${track.title}`),
                            );
                          }}
                        >
                          <Download size={15} /> Descargar offline
                        </button>
                      )}
                      {track.album?.id && (
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setMenuTrackKey(null);
                            navigate({
                              page: "album",
                              provider: track.provider,
                              id: track.album!.id,
                            });
                          }}
                        >
                          <Disc3 size={15} /> Ir al álbum
                        </button>
                      )}
                      {track.artists[0]?.id && (
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setMenuTrackKey(null);
                            navigate({
                              page: "artist",
                              provider: track.provider,
                              id: track.artists[0].id,
                            });
                          }}
                        >
                          <User size={15} /> Ir al artista
                        </button>
                      )}
                    </div>
                  )}
                </div>
              </div>

              <span className="track-duration hide-mobile">{formatDuration(track.durationMs)}</span>
            </div>
          </div>
        );
      })}
    </div>
  );
}
