import { useEffect, useRef, useState } from "react";
import { FolderOpen, FolderPlus, RefreshCw, Trash2, X } from "lucide-react";
import { api } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import {
  formatLocalDirLabel,
  getLocalDirLeafName,
  groupLocalTracksByFolder,
} from "../utils/localFolders";

export function LocalFoldersModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const { t } = useT();
  const { settings, diagnostics, localTracks, showToast } = useSpotMelStore();
  const [scanning, setScanning] = useState(false);
  const dialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (open && !dlg.open) dlg.showModal();
    else if (!open && dlg.open) dlg.close();
  }, [open]);

  const dirs = settings?.localMusicDirs ?? [];
  const folderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder"));
  const countByLeaf = new Map(folderGroups.map((g) => [g.name.toLowerCase(), g.tracks.length]));

  const runScan = async () => {
    setScanning(true);
    try {
      const tracks = await api.scanLocalFiles();
      useSpotMelStore.setState({ localTracks: tracks });
      showToast(t("local.scanDone", { count: tracks.length }));
    } catch (e) {
      showToast(String(e));
    } finally {
      setScanning(false);
    }
  };

  const handleAddFolder = async () => {
    try {
      if (diagnostics?.platform === "android") {
        await api.requestLocalAudioPermission().catch(() => false);
      }
      const picked = await api.pickLocalMusicDir();
      if (!picked) return;
      const currentDirs = useSpotMelStore.getState().settings?.localMusicDirs ?? [];
      if (currentDirs.includes(picked)) {
        await runScan();
        return;
      }
      const nextDirs = [...currentDirs, picked];
      const updated = await api.updateSettings({ localMusicDirs: nextDirs });
      useSpotMelStore.setState({ settings: updated });
      await runScan();
    } catch (e) {
      showToast(String(e));
    }
  };

  const handleRemoveFolder = async (dir: string) => {
    try {
      const currentDirs = useSpotMelStore.getState().settings?.localMusicDirs ?? [];
      const nextDirs = currentDirs.filter((d) => d !== dir);
      const updated = await api.updateSettings({ localMusicDirs: nextDirs });
      useSpotMelStore.setState({ settings: updated });
      await runScan();
    } catch (e) {
      showToast(String(e));
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="spotmel-dialog"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        if (e.target === dialogRef.current) onClose();
      }}
    >
      <div className="dialog-header">
        <div>
          <h3>
            <FolderOpen size={17} /> {t("local.foldersModalTitle")}
          </h3>
          <p className="muted-text">{t("local.subtitle", { count: localTracks.length })}</p>
        </div>
        <button
          type="button"
          className="icon-btn-sm"
          aria-label={t("app.nav.close")}
          onClick={onClose}
        >
          <X size={16} />
        </button>
      </div>

      {dirs.length === 0 ? (
        <p className="muted-text" style={{ margin: "4px 0 12px" }}>
          {t("local.foldersModalEmpty")}
        </p>
      ) : (
        <div className="toggle-list" style={{ marginBottom: 14 }}>
          {dirs.map((dir) => {
            const leaf = getLocalDirLeafName(dir).toLowerCase();
            const count = leaf ? countByLeaf.get(leaf) : undefined;
            return (
              <div key={dir} className="toggle-row" style={{ gap: 8 }}>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <strong
                    title={dir}
                    style={{
                      display: "block",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {formatLocalDirLabel(dir)}
                  </strong>
                  {count !== undefined && (
                    <span className="muted-text">
                      {t("local.folderTracksCount", { count })}
                    </span>
                  )}
                </div>
                <button
                  type="button"
                  className="icon-btn-sm"
                  aria-label={t("set.localRemoveFolder")}
                  title={t("set.localRemoveFolder")}
                  disabled={scanning}
                  onClick={() => void handleRemoveFolder(dir)}
                >
                  <Trash2 size={15} />
                </button>
              </div>
            );
          })}
        </div>
      )}

      <div className="dialog-actions" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
        <button
          type="button"
          className="secondary-btn"
          disabled={scanning}
          onClick={() => void handleAddFolder()}
        >
          <FolderPlus size={15} /> {t("set.localAddFolder")}
        </button>
        <button
          type="button"
          className="primary-btn"
          disabled={scanning}
          onClick={() => void runScan()}
        >
          <RefreshCw size={15} className={scanning ? "spin" : ""} />
          {scanning ? t("set.localScanning") : t("set.localScanNow")}
        </button>
      </div>
    </dialog>
  );
}
