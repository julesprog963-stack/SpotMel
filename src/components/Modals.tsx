import { useEffect, useRef, useState, type FormEvent } from "react";
import { Check, Disc3, Link2, SlidersHorizontal, X } from "lucide-react";
import { api, formatDuration } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import { ShareTrackModal } from "./ShareTrackModal";

export function Modals() {
  const { t } = useT();
  const {
    sourcePickerTrack,
    sourceCandidates,
    sourceLoading,
    closeSourcePicker,
    selectAudioSource,
    createPlaylistModal,
    closeCreatePlaylist,
    submitCreatePlaylist,
    addToPlaylistTrack,
    setAddToPlaylistTrack,
    playlists,
    settings,
    diagnostics,
    initialized,
    welcomeDone,
    updateModalOpen,
    showToast,
  } = useSpotMelStore();

  const [playlistName, setPlaylistName] = useState("");
  const [useSpotify, setUseSpotify] = useState(false);
  const [linksPromptOpen, setLinksPromptOpen] = useState(false);

  const sourceDialogRef = useRef<HTMLDialogElement>(null);
  const createDialogRef = useRef<HTMLDialogElement>(null);
  const addDialogRef = useRef<HTMLDialogElement>(null);
  const linksDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (!initialized || !welcomeDone || updateModalOpen || diagnostics?.platform !== "android") return;
    try {
      if (localStorage.getItem("spotmel-links-onboard-v1") === "1") return;
    } catch {
      // ignore
    }
    const timer = window.setTimeout(() => {
      void api
        .areSpotifyLinksEnabled()
        .then((enabled) => {
          if (!enabled) {
            setLinksPromptOpen(true);
          } else {
            try {
              localStorage.setItem("spotmel-links-onboard-v1", "1");
            } catch {
              // ignore
            }
          }
        })
        .catch(() => {});
    }, 1800);
    return () => window.clearTimeout(timer);
  }, [initialized, welcomeDone, updateModalOpen, diagnostics?.platform]);

  useEffect(() => {
    const dlg = linksDialogRef.current;
    if (!dlg) return;
    if (linksPromptOpen && !dlg.open) dlg.showModal();
    else if (!linksPromptOpen && dlg.open) dlg.close();
  }, [linksPromptOpen]);

  useEffect(() => {
    const dlg = sourceDialogRef.current;
    if (!dlg) return;
    if (sourcePickerTrack && !dlg.open) dlg.showModal();
    else if (!sourcePickerTrack && dlg.open) dlg.close();
  }, [sourcePickerTrack]);

  useEffect(() => {
    const dlg = createDialogRef.current;
    if (!dlg) return;
    if (createPlaylistModal.open && !dlg.open) {
      setPlaylistName("");
      setUseSpotify(Boolean(settings?.spotifyLoggedIn));
      dlg.showModal();
    } else if (!createPlaylistModal.open && dlg.open) {
      dlg.close();
    }
  }, [createPlaylistModal.open, settings?.spotifyLoggedIn, settings?.metadataProvider]);

  useEffect(() => {
    const dlg = addDialogRef.current;
    if (!dlg) return;
    if (addToPlaylistTrack && !dlg.open) dlg.showModal();
    else if (!addToPlaylistTrack && dlg.open) dlg.close();
  }, [addToPlaylistTrack]);

  const onCreateSubmit = (e: FormEvent) => {
    e.preventDefault();
    void submitCreatePlaylist(playlistName, useSpotify);
  };

  return (
    <>
      {/* Audio source switcher modal */}
      <dialog
        ref={sourceDialogRef}
        className="spotmel-dialog wide"
        onCancel={(e) => {
          e.preventDefault();
          closeSourcePicker();
        }}
        onClick={(e) => {
          if (e.target === sourceDialogRef.current) closeSourcePicker();
        }}
      >
        <div className="dialog-header">
          <div>
            <h3>
              <SlidersHorizontal size={17} /> {t("mod.sourcesTitle")}
            </h3>
            {sourcePickerTrack && (
              <p className="muted-text">
                {sourcePickerTrack.title} ·{" "}
                {sourcePickerTrack.artists.map((a) => a.name).join(", ")} (
                {formatDuration(sourcePickerTrack.durationMs)})
              </p>
            )}
          </div>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("app.nav.close")}
            onClick={closeSourcePicker}
          >
            <X size={16} />
          </button>
        </div>

        {sourceLoading ? (
          <div className="dialog-loading">
            <span className="spinner-xs" /> {t("mod.searchingSources")}
          </div>
        ) : sourceCandidates.length === 0 ? (
          <p className="muted-text">{t("mod.noSources")}</p>
        ) : (
          <div className="source-list">
            {sourceCandidates.map((cand) => (
              <button
                key={cand.videoId}
                type="button"
                className="source-option"
                onClick={() => void selectAudioSource(cand)}
              >
                {cand.thumbnailUrl ? (
                  <img src={cand.thumbnailUrl} alt="" className="source-thumb" />
                ) : (
                  <span className="source-thumb fallback">
                    <Disc3 size={18} />
                  </span>
                )}
                <div className="source-meta">
                  <strong>{cand.title}</strong>
                  <span>
                    {cand.uploader} · {formatDuration(cand.durationMs)}
                    {cand.isTopicChannel ? t("mod.officialTopic") : ""}
                  </span>
                </div>
                <span className="source-score">{Math.round(cand.confidence * 100)}%</span>
              </button>
            ))}
          </div>
        )}
      </dialog>

      {/* Create playlist modal */}
      <dialog
        ref={createDialogRef}
        className="spotmel-dialog"
        onCancel={(e) => {
          e.preventDefault();
          closeCreatePlaylist();
        }}
        onClick={(e) => {
          if (e.target === createDialogRef.current) closeCreatePlaylist();
        }}
      >
        <div className="dialog-header">
          <h3>{t("mod.newPlaylist")}</h3>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("app.nav.close")}
            onClick={closeCreatePlaylist}
          >
            <X size={16} />
          </button>
        </div>

        <form onSubmit={onCreateSubmit} className="dialog-form">
          {createPlaylistModal.seedTracks.length > 0 && (
            <p className="seed-banner">
              {t("mod.seedTracks", { count: createPlaylistModal.seedTracks.length })}
            </p>
          )}
          <label className="field">
            <span>{t("mod.playlistName")}</span>
            <input
              type="text"
              autoFocus
              value={playlistName}
              onChange={(e) => setPlaylistName(e.target.value)}
              placeholder={t("mod.playlistPlaceholder")}
            />
          </label>

          {settings?.spotifyLoggedIn && (
            <label className="toggle-row">
              <span>{t("mod.syncAccount")}</span>
              <input
                type="checkbox"
                className="spotmel-switch"
                checked={useSpotify}
                onChange={(e) => setUseSpotify(e.target.checked)}
              />
            </label>
          )}

          <div className="dialog-actions">
            <button type="button" className="secondary-btn" onClick={closeCreatePlaylist}>
              {t("rp.cancel")}
            </button>
            <button type="submit" className="primary-btn">
              {t("mod.createPlaylist")}
            </button>
          </div>
        </form>
      </dialog>

      {/* Add to playlist picker */}
      <dialog
        ref={addDialogRef}
        className="spotmel-dialog"
        onCancel={(e) => {
          e.preventDefault();
          setAddToPlaylistTrack(null);
        }}
        onClick={(e) => {
          if (e.target === addDialogRef.current) setAddToPlaylistTrack(null);
        }}
      >
        <div className="dialog-header">
          <div>
            <h3>{t("mod.addToPlaylist")}</h3>
            {addToPlaylistTrack && <p className="muted-text">{addToPlaylistTrack.title}</p>}
          </div>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("app.nav.close")}
            onClick={() => setAddToPlaylistTrack(null)}
          >
            <X size={16} />
          </button>
        </div>

        <div className="picker-list">
          {playlists.map((pl) => (
            <button
              key={`${pl.provider}:${pl.id}`}
              type="button"
              className="picker-row"
              onClick={async () => {
                if (!addToPlaylistTrack) return;
                const track = addToPlaylistTrack;
                setAddToPlaylistTrack(null);
                try {
                  await api.addTracksToPlaylist(pl.provider, pl.id, [track]);
                  showToast(t("mod.addedToName", { name: pl.name }));
                  void useSpotMelStore.getState().refreshLibrary();
                } catch (err) {
                  showToast(String(err));
                }
              }}
            >
              <span>{pl.name}</span>
              <span className="muted-text">
                {pl.isLocal ? "Local" : pl.provider === "spotify" ? "Spotify" : "YTM"} ·{" "}
                <Check size={14} />
              </span>
            </button>
          ))}
        </div>
      </dialog>

      <dialog
        ref={linksDialogRef}
        className="spotmel-dialog"
        onCancel={(e) => {
          e.preventDefault();
          try {
            localStorage.setItem("spotmel-links-onboard-v1", "1");
          } catch {
            // ignore
          }
          setLinksPromptOpen(false);
        }}
        onClick={(e) => {
          if (e.target === linksDialogRef.current) {
            try {
              localStorage.setItem("spotmel-links-onboard-v1", "1");
            } catch {
              // ignore
            }
            setLinksPromptOpen(false);
          }
        }}
      >
        <div className="dialog-header">
          <div>
            <h3>
              <Link2 size={17} /> {t("linksPrompt.title")}
            </h3>
          </div>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label={t("app.nav.close")}
            onClick={() => {
              try {
                localStorage.setItem("spotmel-links-onboard-v1", "1");
              } catch {
                // ignore
              }
              setLinksPromptOpen(false);
            }}
          >
            <X size={16} />
          </button>
        </div>
        <p className="muted-text" style={{ margin: "0 0 14px", lineHeight: 1.45 }}>
          {t("linksPrompt.desc")}
        </p>
        <div className="dialog-actions">
          <button
            type="button"
            className="secondary-btn"
            onClick={() => {
              try {
                localStorage.setItem("spotmel-links-onboard-v1", "1");
              } catch {
                // ignore
              }
              setLinksPromptOpen(false);
            }}
          >
            {t("linksPrompt.laterBtn")}
          </button>
          <button
            type="button"
            className="primary-btn"
            onClick={() => {
              try {
                localStorage.setItem("spotmel-links-onboard-v1", "1");
              } catch {
                // ignore
              }
              setLinksPromptOpen(false);
              void api.openAndroidLinkSettings();
            }}
          >
            <Link2 size={15} /> {t("linksPrompt.enableBtn")}
          </button>
        </div>
      </dialog>

      <ShareTrackModal />
    </>
  );
}
