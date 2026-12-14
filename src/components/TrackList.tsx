import { useEffect, useMemo, useRef, useState, type DragEvent, type TouchEvent } from "react";
import { createPortal } from "react-dom";
import {
  ArrowDown,
  Disc3,
  Download,
  ExternalLink,
  Heart,
  ListEnd,
  ListPlus,
  MoreVertical,
  Pause,
  Play,
  Share2,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  User,
  X,
} from "lucide-react";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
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
  const { t } = useT();
  const {
    player,
    likedKeys,
    downloads,
    toggleLike,
    navigate,
    openSourcePicker,
    setAddToPlaylistTrack,
    setShareTrack,
    setDragPayload,
    setPlayerState,
    refreshDownloads,
    networkOffline,
    settings,
    showToast,
  } = useSpotMelStore();

  const [menuTrack, setMenuTrack] = useState<Track | null>(null);
  const swipeStateRef = useRef<{
    x: number;
    y: number;
    key: string;
    dx: number;
    swiping: boolean;
    vibed: boolean;
    rowEl: HTMLDivElement | null;
    hintEl: HTMLDivElement | null;
  } | null>(null);

  const downloadMap = useMemo(
    () => new Map(downloads.map((d) => [d.trackKey, d])),
    [downloads],
  );
  const currentKey = player?.currentTrack ? trackKey(player.currentTrack) : null;
  const isPlaying = player?.status === "playing";
  const isOffline = Boolean(networkOffline || settings?.offlineMode);
  const isBulkList = tracks.length > 30;

  const activeIdx = useMemo(
    () => (currentKey ? tracks.findIndex((t) => trackKey(t) === currentKey) : -1),
    [tracks, currentKey],
  );
  const initialWindow = useMemo(
    () => Math.min(tracks.length, Math.max(70, activeIdx >= 0 ? activeIdx + 25 : 70)),
    [tracks.length, activeIdx],
  );
  const [visibleLimit, setVisibleLimit] = useState(initialWindow);
  const loadMoreRef = useRef<HTMLDivElement | null>(null);
  const listIdentity = `${contextUri ?? ""}:${tracks.length}:${tracks[0]?.id ?? ""}`;

  useEffect(() => {
    setVisibleLimit(initialWindow);
  }, [listIdentity]);

  useEffect(() => {
    if (visibleLimit >= tracks.length) return;
    const sentinel = loadMoreRef.current;
    if (!sentinel || typeof IntersectionObserver === "undefined") return;
    const obs = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setVisibleLimit((cur) => Math.min(tracks.length, cur + 80));
        }
      },
      { rootMargin: "700px 0px" },
    );
    obs.observe(sentinel);
    return () => obs.disconnect();
  }, [visibleLimit, tracks.length]);

  const renderedTracks = useMemo(
    () => (visibleLimit >= tracks.length ? tracks : tracks.slice(0, visibleLimit)),
    [tracks, visibleLimit],
  );

  const handlePlayRow = async (index: number, track: Track) => {
    const key = trackKey(track);
    const dl = downloadMap.get(key);
    const hasLocal = dl?.status === "completed" || Boolean(track.localPath);
    if (isOffline && !hasLocal) {
      showToast(t("tracks.needDownloadOffline"));
      return;
    }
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

  const handleTouchStart = (e: TouchEvent<HTMLDivElement>, key: string) => {
    const t = e.touches[0];
    if (!t) return;
    const rowEl = e.currentTarget;
    const hintEl = rowEl.parentElement?.querySelector(".swipe-queue-hint") as HTMLDivElement | null;
    swipeStateRef.current = {
      x: t.clientX,
      y: t.clientY,
      key,
      dx: 0,
      swiping: false,
      vibed: false,
      rowEl,
      hintEl,
    };
  };

  const handleTouchMove = (e: TouchEvent<HTMLDivElement>, key: string) => {
    const st = swipeStateRef.current;
    if (!st || st.key !== key) return;
    const t = e.touches[0];
    if (!t) return;
    const dx = t.clientX - st.x;
    const dy = Math.abs(t.clientY - st.y);

    if (!st.swiping) {
      if (dy > 12 && dy > Math.abs(dx)) {
        swipeStateRef.current = null;
        return;
      }
      if (dx > 10 && dx > dy * 1.25) {
        st.swiping = true;
        if (st.rowEl) {
          st.rowEl.dataset.swiping = "true";
          st.rowEl.style.transition = "none";
        }
      } else {
        return;
      }
    }

    const clamped = Math.max(0, Math.min(dx, 92));
    st.dx = clamped;
    if (st.rowEl) {
      st.rowEl.style.transform = `translate3d(${clamped}px, 0, 0)`;
    }
    if (st.hintEl) {
      st.hintEl.style.opacity = clamped > 4 ? "1" : "0";
      st.hintEl.style.width = `${clamped}px`;
      st.hintEl.dataset.ready = clamped >= 56 ? "true" : "false";
    }
    if (clamped >= 56 && !st.vibed) {
      st.vibed = true;
      try {
        navigator.vibrate?.(10);
      } catch {
        // ignore
      }
    }
  };

  const handleTouchEnd = async (track: Track, key: string) => {
    const st = swipeStateRef.current;
    swipeStateRef.current = null;
    if (!st || st.key !== key) return;

    const committed = st.dx >= 56;
    if (st.rowEl) {
      st.rowEl.style.transition = "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)";
      st.rowEl.style.transform = "translate3d(0, 0, 0)";
      delete st.rowEl.dataset.swiping;
    }
    if (st.hintEl) {
      st.hintEl.style.opacity = "0";
      st.hintEl.style.width = "0px";
      st.hintEl.dataset.ready = "false";
    }
    if (committed) {
      const snap = await api.addToQueue([track]);
      setPlayerState(snap);
      showToast(t("tracks.addedToQueue", { title: track.title }));
    }
  };

  if (tracks.length === 0) {
    return (
      <div className="empty-state">
        <p>{t("tracks.empty")}</p>
      </div>
    );
  }

  return (
    <div className="track-list" role="list">
      {!hideHeader && (
        <div className="track-list-header" aria-hidden="true">
          <span>#</span>
          <span>{t("tracks.colTitle")}</span>
          {showAlbum && <span className="hide-mobile">{t("tracks.colAlbum")}</span>}
          <span className="track-col-actions">{t("tracks.colActions")}</span>
          <span className="track-col-duration">{t("tracks.colDuration")}</span>
        </div>
      )}

      {renderedTracks.map((track, idx) => {
        const key = `${trackKey(track)}:${idx}`;
        const tKey = trackKey(track);
        const active = currentKey === tKey;
        const liked = likedKeys.has(tKey);
        const dl = downloadMap.get(tKey);
        const isDownloaded = dl?.status === "completed";
        const isDownloading = dl?.status === "downloading" || dl?.status === "waiting";
        const offlineUnavailable = isOffline && !isDownloaded && !track.localPath;

        return (
          <div
            key={key}
            role="listitem"
            className="track-row-wrap"
            data-bulk={isBulkList}
            style={isBulkList ? undefined : { animationDelay: `${Math.min(idx * 22, 220)}ms` }}
          >
            <div className="swipe-queue-hint" aria-hidden="true">
              <ListPlus size={19} />
            </div>
            <div
              className="track-row"
              data-active={active}
              data-show-album={showAlbum}
              data-offline-disabled={offlineUnavailable}
              draggable
              onDragStart={(e) => handleDragStart(e, track)}
              onDragEnd={() => setDragPayload(null)}
              onTouchStart={(e) => handleTouchStart(e, key)}
              onTouchMove={(e) => handleTouchMove(e, key)}
              onTouchEnd={() => void handleTouchEnd(track, key)}
              onTouchCancel={() => void handleTouchEnd(track, key)}
              onDoubleClick={() => void handlePlayRow(idx, track)}
            >
              <button
                type="button"
                className="track-num-btn hide-mobile"
                aria-label={
                  active && isPlaying
                    ? t("tracks.pauseAria", { title: track.title })
                    : t("tracks.playAria", { title: track.title })
                }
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
                        title={t("tracks.downloadedTooltip")}
                        aria-label={t("tracks.downloadedAria")}
                      >
                        <ArrowDown size={10} strokeWidth={3} />
                      </span>
                    )}
                    {isDownloading && (
                      <span className="dl-progress-badge" title={t("tracks.downloadingTooltip")}>
                        {Math.round((dl?.progress ?? 0) * 100)}%
                      </span>
                    )}
                    {track.explicit && <span className="explicit-tag">E</span>}
                    <div className="track-artists">
                      {track.artists.map((artist, aIdx) => (
                        <span key={`${artist.id || artist.name}-${aIdx}`}>
                          {aIdx > 0 && ", "}
                          {artist.id || artist.name ? (
                            <button
                              type="button"
                              className="inline-link"
                              onClick={(ev) => {
                                ev.stopPropagation();
                                navigate({
                                  page: "artist",
                                  provider: track.provider,
                                  id: artist.id || artist.name,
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
                  aria-label={liked ? t("tracks.unlike") : t("tracks.like")}
                  onClick={() => void toggleLike(track)}
                  title={liked ? t("tracks.unlikeTitle") : t("tracks.likeTitle")}
                >
                  <Heart size={16} fill={liked ? "currentColor" : "none"} />
                </button>

                <button
                  type="button"
                  className="icon-btn-sm"
                  aria-label={t("tracks.optionsFor", { title: track.title })}
                  onClick={(e) => {
                    e.stopPropagation();
                    setMenuTrack(track);
                  }}
                >
                  <MoreVertical size={17} />
                </button>
              </div>

              <span className="track-duration hide-mobile">{formatDuration(track.durationMs)}</span>
            </div>
          </div>
        );
      })}

      {visibleLimit < tracks.length && (
        <div
          ref={loadMoreRef}
          className="track-load-more"
          style={{ padding: "14px 8px", textAlign: "center", opacity: 0.75 }}
        >
          <button
            type="button"
            className="ghost-btn"
            onClick={() => setVisibleLimit((cur) => Math.min(tracks.length, cur + 120))}
          >
            {t("tracks.showingMore", { shown: renderedTracks.length, total: tracks.length })}
          </button>
        </div>
      )}

      {/* Fixed bottom Track Action Sheet via React Portal — always above mini-player & bottom nav */}
      {menuTrack &&
        createPortal(
          (() => {
            const mKey = trackKey(menuTrack);
            const mDl = downloadMap.get(mKey);
            const mDownloaded = mDl?.status === "completed";
            return (
              <div
                className="track-sheet-backdrop"
                role="presentation"
                onClick={() => setMenuTrack(null)}
              >
                <div
                  className="track-action-sheet"
                  role="dialog"
                  aria-label={t("tracks.optionsFor", { title: menuTrack.title })}
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="track-sheet-head">
                    {menuTrack.coverUrl ? (
                      <img src={menuTrack.coverUrl} alt="" className="track-sheet-cover" />
                    ) : (
                      <span className="track-sheet-cover fallback">
                        <Disc3 size={20} />
                      </span>
                    )}
                    <div className="track-sheet-meta">
                      <strong>{menuTrack.title}</strong>
                      <span>{menuTrack.artists.map((a) => a.name).join(", ") || t("home.artistFallback")}</span>
                    </div>
                    <button
                      type="button"
                      className="icon-btn-sm"
                      aria-label={t("tracks.closeMenu")}
                      onClick={() => setMenuTrack(null)}
                    >
                      <X size={18} />
                    </button>
                  </div>

                  <div className="track-sheet-actions" role="menu">
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        void api.playNext([tTrack]).then((snap) => {
                          setPlayerState(snap);
                          showToast(t("tracks.playNextToast", { title: tTrack.title }));
                        });
                      }}
                    >
                      <ListEnd size={18} /> {t("tracks.playNext")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        void api.addToQueue([tTrack]).then((snap) => {
                          setPlayerState(snap);
                          showToast(t("tracks.addedToQueue", { title: tTrack.title }));
                        });
                      }}
                    >
                      <ListPlus size={18} /> {t("tracks.addToQueue")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        setAddToPlaylistTrack(tTrack);
                      }}
                    >
                      <Sparkles size={18} /> {t("tracks.addToPlaylist")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        setShareTrack(tTrack);
                      }}
                    >
                      <Share2 size={18} /> {t("tracks.shareTrack")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        showToast(t("ext.openingSpotify"));
                        void api.openTrackInSpotify(tTrack).catch(() => {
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
                        const tTrack = menuTrack;
                        setMenuTrack(null);
                        void openSourcePicker(tTrack);
                      }}
                    >
                      <SlidersHorizontal size={18} /> {t("tracks.changeSource")}
                    </button>
                    {mDownloaded ? (
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          const tTrack = menuTrack;
                          setMenuTrack(null);
                          void api.deleteDownload(mKey).then(() => {
                            void refreshDownloads();
                            showToast(t("tracks.downloadRemoved", { title: tTrack.title }));
                          });
                        }}
                      >
                        <Trash2 size={18} /> {t("tracks.removeDownload")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          const tTrack = menuTrack;
                          setMenuTrack(null);
                          void api.downloadTracks([tTrack]).then(() =>
                            showToast(t("tracks.downloadingTrack", { title: tTrack.title })),
                          );
                        }}
                      >
                        <Download size={18} /> {t("tracks.downloadOffline")}
                      </button>
                    )}
                    {menuTrack.album?.id && (
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          const tTrack = menuTrack;
                          setMenuTrack(null);
                          navigate({
                            page: "album",
                            provider: tTrack.provider,
                            id: tTrack.album!.id,
                          });
                        }}
                      >
                        <Disc3 size={18} /> {t("tracks.goToAlbum")}
                      </button>
                    )}
                    {(menuTrack.artists[0]?.id || menuTrack.artists[0]?.name) && (
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          const tTrack = menuTrack;
                          setMenuTrack(null);
                          navigate({
                            page: "artist",
                            provider: tTrack.provider,
                            id: tTrack.artists[0].id || tTrack.artists[0].name,
                          });
                        }}
                      >
                        <User size={18} /> {t("tracks.goToArtist")}
                      </button>
                    )}
                  </div>
                </div>
              </div>
            );
          })(),
          document.body,
        )}
    </div>
  );
}
