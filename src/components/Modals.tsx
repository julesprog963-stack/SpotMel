import { useEffect, useRef, useState, type FormEvent } from "react";
import { Check, Disc3, SlidersHorizontal, X } from "lucide-react";
import { api, formatDuration } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";

export function Modals() {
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
    showToast,
  } = useSpotMelStore();

  const [playlistName, setPlaylistName] = useState("");
  const [useSpotify, setUseSpotify] = useState(false);

  const sourceDialogRef = useRef<HTMLDialogElement>(null);
  const createDialogRef = useRef<HTMLDialogElement>(null);
  const addDialogRef = useRef<HTMLDialogElement>(null);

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
      setUseSpotify(Boolean(settings?.spotifyLoggedIn && settings.metadataProvider === "spotify"));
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
              <SlidersHorizontal size={17} /> Fuentes alternativas en YouTube Music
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
            aria-label="Cerrar"
            onClick={closeSourcePicker}
          >
            <X size={16} />
          </button>
        </div>

        {sourceLoading ? (
          <div className="dialog-loading">
            <span className="spinner-xs" /> Buscando mejores coincidencias de audio...
          </div>
        ) : sourceCandidates.length === 0 ? (
          <p className="muted-text">No se encontraron alternativas.</p>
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
                    {cand.isTopicChannel ? " · Canal oficial Topic" : ""}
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
          <h3>Nueva playlist</h3>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label="Cerrar"
            onClick={closeCreatePlaylist}
          >
            <X size={16} />
          </button>
        </div>

        <form onSubmit={onCreateSubmit} className="dialog-form">
          {createPlaylistModal.seedTracks.length > 0 && (
            <p className="seed-banner">
              Se incluirán {createPlaylistModal.seedTracks.length} canción(es) arrastrada(s).
            </p>
          )}
          <label className="field">
            <span>Nombre de la playlist</span>
            <input
              type="text"
              autoFocus
              value={playlistName}
              onChange={(e) => setPlaylistName(e.target.value)}
              placeholder="Ej. Noche de estudio"
            />
          </label>

          {settings?.spotifyLoggedIn && (
            <label className="toggle-row">
              <span>Crear también en mi cuenta de Spotify</span>
              <input
                type="checkbox"
                checked={useSpotify}
                onChange={(e) => setUseSpotify(e.target.checked)}
              />
            </label>
          )}

          <div className="dialog-actions">
            <button type="button" className="secondary-btn" onClick={closeCreatePlaylist}>
              Cancelar
            </button>
            <button type="submit" className="primary-btn">
              Crear playlist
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
            <h3>Añadir a una playlist</h3>
            {addToPlaylistTrack && <p className="muted-text">{addToPlaylistTrack.title}</p>}
          </div>
          <button
            type="button"
            className="icon-btn-sm"
            aria-label="Cerrar"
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
                  showToast(`Añadida a "${pl.name}"`);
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
    </>
  );
}
