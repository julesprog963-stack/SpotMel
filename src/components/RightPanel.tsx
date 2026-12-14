import { useEffect, useRef, useState, type DragEvent } from "react";
import {
  Copy,
  Disc3,
  GripVertical,
  History,
  ListMusic,
  Mic2,
  Radio,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  UserMinus,
  Users,
  X,
} from "lucide-react";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { LyricsData, QueueItem, Track } from "../types";

export function RightPanel() {
  const { t } = useT();
  const {
    rightPanel,
    setRightPanel,
    player,
    setPlayerState,
    dragPayload,
    setDragPayload,
    openSourcePicker,
    navigate,
    showToast,
  } = useSpotMelStore();

  const [queueSubTab, setQueueSubTab] = useState<"queue" | "history">("queue");
  const [dropSlot, setDropSlot] = useState<string | null>(null);
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);
  const [lyrics, setLyrics] = useState<LyricsData | null>(null);

  const [jamName, setJamName] = useState(player?.jam.displayName || "SpotMel");
  const [joinUrl, setJoinUrl] = useState("");
  const [joinCode, setJoinCode] = useState("");
  const [jamBusy, setJamBusy] = useState(false);

  const confirmDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = confirmDialogRef.current;
    if (!dialog) return;
    if (confirmClearOpen && !dialog.open) {
      dialog.showModal();
    } else if (!confirmClearOpen && dialog.open) {
      dialog.close();
    }
  }, [confirmClearOpen]);

  useEffect(() => {
    const current = player?.currentTrack;
    if (!current || rightPanel !== "nowPlaying") return;
    let cancelled = false;
    api
      .getLyrics(current)
      .then((res) => {
        if (!cancelled) setLyrics(res);
      })
      .catch(() => {
        if (!cancelled) setLyrics(null);
      });
    return () => {
      cancelled = true;
    };
  }, [player?.currentTrack ? trackKey(player.currentTrack) : null, rightPanel]);

  if (!rightPanel) return null;

  const extractTracks = (e: DragEvent): Track[] => {
    if (dragPayload?.tracks?.length) return dragPayload.tracks;
    try {
      const raw = e.dataTransfer.getData("application/x-spotmel-tracks");
      if (raw) return JSON.parse(raw) as Track[];
    } catch {
      // ignore
    }
    return [];
  };

  const handleDropOnQueueItem = async (
    e: DragEvent,
    targetUid: string | null,
    after: boolean,
  ) => {
    e.preventDefault();
    setDropSlot(null);
    if (dragPayload?.kind === "queue_item" && dragPayload.queueUid && targetUid) {
      const fromUid = dragPayload.queueUid;
      setDragPayload(null);
      if (fromUid === targetUid) return;
      const snap = await api.reorderQueue(fromUid, targetUid, after);
      setPlayerState(snap);
      return;
    }

    const tracks = extractTracks(e);
    setDragPayload(null);
    if (!tracks.length) return;
    const snap = await api.insertIntoQueue(tracks, targetUid, after);
    setPlayerState(snap);
    showToast(t("player.addedMultiQueue", { count: tracks.length }));
  };

  const startQueueItemDrag = (e: DragEvent, item: QueueItem) => {
    setDragPayload({ kind: "queue_item", tracks: [item.track], queueUid: item.uid });
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("application/x-spotmel-tracks", JSON.stringify([item.track]));
  };

  const startHost = async () => {
    setJamBusy(true);
    try {
      const jam = await api.startJamHost(jamName.trim() || undefined);
      const snap = await api.getPlayerState();
      setPlayerState(snap);
      showToast(t("rp.jamStarted", { code: jam.roomCode ?? "" }));
    } catch (e) {
      showToast(t("rp.jamStartErr", { err: String(e) }));
    } finally {
      setJamBusy(false);
    }
  };

  const joinRoom = async () => {
    if (!joinUrl.trim() || !joinCode.trim()) return;
    setJamBusy(true);
    try {
      await api.joinJamRoom(joinUrl.trim(), joinCode.trim(), jamName.trim() || undefined);
      const snap = await api.getPlayerState();
      setPlayerState(snap);
      showToast(t("rp.jamJoined", { code: joinCode.trim().toUpperCase() }));
    } catch (e) {
      showToast(t("rp.jamJoinErr", { err: String(e) }));
    } finally {
      setJamBusy(false);
    }
  };

  const leaveJam = async () => {
    await api.leaveJam();
    const snap = await api.getPlayerState();
    setPlayerState(snap);
    showToast(t("rp.jamLeft"));
  };

  const currentTrack = player?.currentTrack ?? null;
  const nextInQueue = player?.nextInQueue ?? [];
  const contextQueue = player?.contextQueue ?? [];
  const history = player?.history ?? [];
  const jam = player?.jam;

  return (
    <aside className="right-panel" aria-label={t("rp.aria")}>
      <div className="right-panel-tabs">
        <button
          type="button"
          className="panel-tab"
          data-active={rightPanel === "queue"}
          onClick={() => setRightPanel("queue")}
        >
          <ListMusic size={15} /> {t("rp.tabQueue")}
        </button>
        <button
          type="button"
          className="panel-tab"
          data-active={rightPanel === "nowPlaying"}
          onClick={() => setRightPanel("nowPlaying")}
        >
          <Disc3 size={15} /> {t("rp.tabNowPlaying")}
        </button>
        <button
          type="button"
          className="panel-tab"
          data-active={rightPanel === "jam"}
          onClick={() => setRightPanel("jam")}
        >
          <Radio size={15} /> {t("rp.tabJam")}
        </button>
        <button
          type="button"
          className="icon-btn-sm"
          aria-label={t("rp.close")}
          onClick={() => setRightPanel(null)}
        >
          <X size={16} />
        </button>
      </div>

      {rightPanel === "queue" && (
        <div className="right-panel-body">
          <div className="subtab-row">
            <button
              type="button"
              className="chip"
              aria-selected={queueSubTab === "queue"}
              onClick={() => setQueueSubTab("queue")}
            >
              {t("rp.tabQueue")}
            </button>
            <button
              type="button"
              className="chip"
              aria-selected={queueSubTab === "history"}
              onClick={() => setQueueSubTab("history")}
            >
              <History size={13} /> {t("rp.recents")}
            </button>
          </div>

          {queueSubTab === "queue" ? (
            <>
              {currentTrack && (
                <section className="queue-section">
                  <h4>{t("rp.playingNow")}</h4>
                  <div className="queue-card active">
                    {currentTrack.coverUrl ? (
                      <img src={currentTrack.coverUrl} alt="" className="queue-thumb" />
                    ) : (
                      <span className="queue-thumb fallback">
                        <Disc3 size={16} />
                      </span>
                    )}
                    <div className="queue-meta">
                      <strong>{currentTrack.title}</strong>
                      <span>{currentTrack.artists.map((a) => a.name).join(", ")}</span>
                    </div>
                  </div>
                </section>
              )}

              <section
                className="queue-section drop-zone"
                data-drop-active={dropSlot === "nextInQueue"}
                onDragOver={(e) => {
                  e.preventDefault();
                  setDropSlot("nextInQueue");
                }}
                onDragLeave={() => setDropSlot(null)}
                onDrop={(e) => void handleDropOnQueueItem(e, null, true)}
              >
                <div className="queue-section-header">
                  <h4>{t("rp.nextInQueue", { count: nextInQueue.length })}</h4>
                  {nextInQueue.length > 0 && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => setConfirmClearOpen(true)}
                    >
                      {t("rp.clearQueue")}
                    </button>
                  )}
                </div>

                {nextInQueue.length === 0 ? (
                  <p className="queue-drop-hint">
                    {t("rp.queueDropHint")}
                  </p>
                ) : (
                  nextInQueue.map((item) => (
                    <div
                      key={item.uid}
                      className="queue-card"
                      data-drop-active={dropSlot === item.uid}
                      draggable
                      onDragStart={(e) => startQueueItemDrag(e, item)}
                      onDragEnd={() => setDragPayload(null)}
                      onDragOver={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        setDropSlot(item.uid);
                      }}
                      onDrop={(e) => {
                        e.stopPropagation();
                        const rect = e.currentTarget.getBoundingClientRect();
                        const after = e.clientY - rect.top > rect.height / 2;
                        void handleDropOnQueueItem(e, item.uid, after);
                      }}
                    >
                      <GripVertical size={14} className="drag-handle" aria-hidden="true" />
                      {item.track.coverUrl ? (
                        <img src={item.track.coverUrl} alt="" className="queue-thumb" />
                      ) : (
                        <span className="queue-thumb fallback">
                          <Disc3 size={15} />
                        </span>
                      )}
                      <button
                        type="button"
                        className="queue-meta-btn"
                        onClick={() => void api.jumpToQueueItem(item.uid).then(setPlayerState)}
                      >
                        <strong>{item.track.title}</strong>
                        <span>
                          {item.track.artists.map((a) => a.name).join(", ")}
                          {item.queuedBy ? t("rp.addedBy", { name: item.queuedBy }) : ""}
                        </span>
                      </button>
                      <button
                        type="button"
                        className="icon-btn-sm"
                        aria-label={t("rp.removeFromQueue", { title: item.track.title })}
                        onClick={() => void api.removeFromQueue(item.uid).then(setPlayerState)}
                      >
                        <Trash2 size={14} />
                      </button>
                    </div>
                  ))
                )}
              </section>

              <section className="queue-section">
                <div className="queue-section-header">
                  <h4>{t("rp.nextFrom", { label: player?.contextLabel ?? t("rp.yourSelection") })}</h4>
                  {player?.shuffleMode === "smart_shuffle" && (
                    <button
                      type="button"
                      className="link-btn"
                      title={t("rp.undoTitle")}
                      onClick={() => void api.undoRemoveRecommendation().then(setPlayerState)}
                    >
                      <RotateCcw size={13} /> {t("rp.undo")}
                    </button>
                  )}
                </div>

                {contextQueue.length === 0 ? (
                  <p className="muted-text">{t("rp.contextEmpty")}</p>
                ) : (
                  contextQueue.map((item) => (
                    <div
                      key={item.uid}
                      className="queue-card"
                      data-drop-active={dropSlot === item.uid}
                      draggable
                      onDragStart={(e) => startQueueItemDrag(e, item)}
                      onDragOver={(e) => {
                        e.preventDefault();
                        setDropSlot(item.uid);
                      }}
                      onDrop={(e) => {
                        const rect = e.currentTarget.getBoundingClientRect();
                        const after = e.clientY - rect.top > rect.height / 2;
                        void handleDropOnQueueItem(e, item.uid, after);
                      }}
                    >
                      <GripVertical size={14} className="drag-handle" aria-hidden="true" />
                      {item.track.coverUrl ? (
                        <img src={item.track.coverUrl} alt="" className="queue-thumb" />
                      ) : (
                        <span className="queue-thumb fallback">
                          <Disc3 size={15} />
                        </span>
                      )}
                      <button
                        type="button"
                        className="queue-meta-btn"
                        onClick={() => void api.jumpToQueueItem(item.uid).then(setPlayerState)}
                      >
                        <strong>
                          {item.isSmartRec && (
                            <Sparkles size={12} className="smart-icon" aria-label={t("rp.recBadge")} />
                          )}{" "}
                          {item.track.title}
                        </strong>
                        <span>{item.track.artists.map((a) => a.name).join(", ")}</span>
                      </button>
                      <button
                        type="button"
                        className="icon-btn-sm"
                        aria-label={t("rp.removeItem", { title: item.track.title })}
                        onClick={() => void api.removeFromQueue(item.uid).then(setPlayerState)}
                      >
                        <X size={14} />
                      </button>
                    </div>
                  ))
                )}
              </section>
            </>
          ) : (
            <section className="queue-section">
              <h4>{t("rp.recentlyPlayed")}</h4>
              {history.length === 0 ? (
                <p className="muted-text">{t("rp.noHistory")}</p>
              ) : (
                [...history].reverse().map((item) => (
                  <div key={item.uid} className="queue-card">
                    {item.track.coverUrl ? (
                      <img src={item.track.coverUrl} alt="" className="queue-thumb" />
                    ) : (
                      <span className="queue-thumb fallback">
                        <Disc3 size={15} />
                      </span>
                    )}
                    <button
                      type="button"
                      className="queue-meta-btn"
                      onClick={() =>
                        void api.playContext([item.track], 0, t("rp.recentHistoryCtx")).then(setPlayerState)
                      }
                    >
                      <strong>{item.track.title}</strong>
                      <span>{item.track.artists.map((a) => a.name).join(", ")}</span>
                    </button>
                  </div>
                ))
              )}
            </section>
          )}
        </div>
      )}

      {rightPanel === "nowPlaying" && (
        <div className="right-panel-body">
          {!currentTrack ? (
            <div className="empty-state">
              <p>{t("rp.pickTrackHint")}</p>
            </div>
          ) : (
            <div className="now-playing-card">
              {currentTrack.coverUrl ? (
                <img src={currentTrack.coverUrl} alt={currentTrack.title} className="np-art" />
              ) : (
                <div className="np-art np-art-fallback">
                  <Disc3 size={48} />
                </div>
              )}

              <div className="np-title-block">
                <h3>{currentTrack.title}</h3>
                <p>
                  {currentTrack.artists[0]?.id || currentTrack.artists[0]?.name ? (
                    <button
                      type="button"
                      className="inline-link"
                      onClick={() =>
                        navigate({
                          page: "artist",
                          provider: currentTrack.provider,
                          id: currentTrack.artists[0].id || currentTrack.artists[0].name,
                        })
                      }
                    >
                      {currentTrack.artists.map((a) => a.name).join(", ")}
                    </button>
                  ) : (
                    currentTrack.artists.map((a) => a.name).join(", ")
                  )}
                </p>
              </div>

              <div className="source-chip-box">
                <div>
                  <span className="muted-label">{t("rp.activeAudioSource")}</span>
                  <strong>
                    {player?.activeSource
                      ? `${player.activeSource.title} · ${player.activeSource.uploader}`
                      : currentTrack.localPath
                        ? t("rp.localOfflineFile")
                        : t("rp.ytmAuto")}
                  </strong>
                  {player?.activeSource && (
                    <span className="muted-text">
                      {formatDuration(player.activeSource.durationMs)}
                      {player.activeSource.isTopicChannel ? t("rp.officialTopic") : ""}
                    </span>
                  )}
                </div>
                <button
                  type="button"
                  className="pill-btn"
                  onClick={() => void openSourcePicker(currentTrack)}
                >
                  <SlidersHorizontal size={14} /> {t("rp.change")}
                </button>
              </div>

              <div className="lyrics-preview-card">
                <div className="queue-section-header">
                  <h4>
                    <Mic2 size={14} /> {t("sp.lyrics")}
                  </h4>
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => navigate({ page: "lyrics" })}
                  >
                    {t("rp.fullscreen")}
                  </button>
                </div>
                {lyrics?.lines?.length ? (() => {
                  const pMs = player?.positionMs ?? 0;
                  let miniActive = -1;
                  if (lyrics.synced || lyrics.lines.some((l) => l.timeMs !== null)) {
                    for (let i = 0; i < lyrics.lines.length; i++) {
                      const tm = lyrics.lines[i].timeMs;
                      if (tm !== null && tm <= pMs + 220) miniActive = i;
                    }
                  }
                  const start = Math.max(0, miniActive - 3);
                  const slice = lyrics.lines.slice(start, start + 12);
                  return (
                    <div className="lyrics-mini-scroll">
                      {slice.map((line, idx) => {
                        const globalIdx = start + idx;
                        return (
                          <p
                            key={globalIdx}
                            style={
                              globalIdx === miniActive
                                ? { color: "var(--accent)", fontWeight: 700 }
                                : undefined
                            }
                          >
                            {line.text || "♪"}
                          </p>
                        );
                      })}
                    </div>
                  );
                })() : (
                  <p className="muted-text">
                    {lyrics?.plain ? lyrics.plain.slice(0, 280) : t("rp.noLyricsYet")}
                  </p>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {rightPanel === "jam" && (
        <div className="right-panel-body jam-panel">
          <div className="jam-hero">
            <Radio size={24} />
            <div>
              <h3>Jam</h3>
              <p>{t("rp.jamDesc")}</p>
            </div>
          </div>

          <label className="field">
            <span>{t("rp.yourName")}</span>
            <input
              type="text"
              value={jamName}
              onChange={(e) => setJamName(e.target.value)}
              placeholder={t("rp.namePlaceholder")}
            />
          </label>

          {!jam?.active ? (
            <>
              <button
                type="button"
                className="primary-btn full-width"
                disabled={jamBusy}
                onClick={() => void startHost()}
              >
                {t("rp.startJamHost")}
              </button>

              <div className="divider-label">{t("rp.orJoin")}</div>

              <label className="field">
                <span>{t("rp.jamUrl")}</span>
                <input
                  type="url"
                  value={joinUrl}
                  onChange={(e) => setJoinUrl(e.target.value)}
                  placeholder="http://192.168.1.50:43892"
                />
              </label>

              <label className="field">
                <span>{t("rp.roomCode")}</span>
                <input
                  type="text"
                  value={joinCode}
                  onChange={(e) => setJoinCode(e.target.value.toUpperCase())}
                  placeholder="ABC123"
                />
              </label>

              <button
                type="button"
                className="secondary-btn full-width"
                disabled={jamBusy || !joinUrl.trim() || !joinCode.trim()}
                onClick={() => void joinRoom()}
              >
                {t("rp.joinJam")}
              </button>
            </>
          ) : (
            <div className="jam-active-box">
              <div className="jam-code-card">
                <span className="muted-label">{t("rp.activeRoom")}</span>
                <strong>{jam.roomCode}</strong>
                {jam.connectUrl && (
                  <button
                    type="button"
                    className="copy-url-btn"
                    onClick={() => {
                      void navigator.clipboard.writeText(jam.connectUrl!);
                      showToast(t("rp.jamLinkCopied"));
                    }}
                  >
                    <Copy size={14} /> {jam.connectUrl}
                  </button>
                )}
              </div>

              <div className="queue-section">
                <h4>
                  <Users size={14} /> {t("rp.participants", { count: jam.participants.length })}
                </h4>
                {jam.participants.map((p) => (
                  <div key={p.id} className="participant-row">
                    <span>
                      {p.name} {p.isHost && <em>(Host)</em>}
                    </span>
                    {jam.isHost && !p.isHost && (
                      <button
                        type="button"
                        className="icon-btn-sm"
                        title={t("rp.kick", { name: p.name })}
                        onClick={() =>
                          void api.kickJamParticipant(p.id).then(async () => {
                            setPlayerState(await api.getPlayerState());
                          })
                        }
                      >
                        <UserMinus size={14} />
                      </button>
                    )}
                  </div>
                ))}
              </div>

              <button type="button" className="danger-btn full-width" onClick={() => void leaveJam()}>
                {t("rp.leaveJam")}
              </button>
            </div>
          )}
        </div>
      )}

      <dialog
        ref={confirmDialogRef}
        className="spotmel-dialog"
        onCancel={(e) => {
          e.preventDefault();
          setConfirmClearOpen(false);
        }}
        onClick={(e) => {
          if (e.target === confirmDialogRef.current) {
            setConfirmClearOpen(false);
          }
        }}
      >
        <h3>{t("rp.clearDialogTitle")}</h3>
        <p>{t("rp.clearDialogBody", { count: nextInQueue.length })}</p>
        <div className="dialog-actions">
          <button
            type="button"
            className="secondary-btn"
            onClick={() => setConfirmClearOpen(false)}
          >
            {t("rp.cancel")}
          </button>
          <button
            type="button"
            className="primary-btn"
            onClick={() => {
              setConfirmClearOpen(false);
              void api.clearNextInQueue().then(setPlayerState);
            }}
          >
            {t("rp.clearQueue")}
          </button>
        </div>
      </dialog>
    </aside>
  );
}
