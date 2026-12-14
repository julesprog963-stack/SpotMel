import { useEffect, useRef } from "react";
import { Download, ExternalLink, Sparkles, X } from "lucide-react";
import { api, formatBytes } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";

export function UpdateModal({ suspended = false }: { suspended?: boolean }) {
  const { t } = useT();
  const { updateInfo, updateModalOpen, welcomeDone, closeUpdateModal, showToast } =
    useSpotMelStore();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const openedAtRef = useRef<number>(0);
  const isSuspended = suspended || !welcomeDone;

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (!isSuspended && updateModalOpen && updateInfo && !dlg.open) {
      openedAtRef.current = performance.now();
      try {
        dlg.showModal();
      } catch {
        dlg.setAttribute("open", "");
      }
    } else if ((isSuspended || !updateModalOpen) && dlg.open) {
      try {
        dlg.close();
      } catch {
        dlg.removeAttribute("open");
      }
    }
  }, [isSuspended, updateModalOpen, updateInfo]);

  if (!updateInfo) return null;

  const handleOpen = async (url: string) => {
    try {
      await api.openReleaseUrl(url);
    } catch (e) {
      showToast(String(e));
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="spotmel-dialog update-dialog"
      onCancel={(e) => {
        e.preventDefault();
        if (performance.now() - openedAtRef.current < 450) return;
        closeUpdateModal(false);
      }}
    >
      <div className="dialog-header">
        <div className="update-title-block">
          <div className="update-version-pill">
            <Sparkles size={13} />
            <span>
              v{updateInfo.currentVersion} → v{updateInfo.latestVersion}
            </span>
            {updateInfo.assetSizeBytes ? (
              <span className="update-size-tag">
                {formatBytes(updateInfo.assetSizeBytes)}
              </span>
            ) : null}
          </div>
          <h3>{t("upd.available")}</h3>
          <p className="muted-label">{updateInfo.title}</p>
        </div>
        <button
          type="button"
          className="icon-btn"
          aria-label={t("upd.closeAria")}
          onClick={() => closeUpdateModal(false)}
        >
          <X size={18} />
        </button>
      </div>

      <div className="update-changelog-box">
        <span className="update-section-label">{t("upd.changelog")}</span>
        {updateInfo.highlights.length > 0 ? (
          <ul className="update-changelog-list">
            {updateInfo.highlights.map((item, idx) => (
              <li key={idx}>{item}</li>
            ))}
          </ul>
        ) : (
          <p className="update-notes-fallback">
            {updateInfo.notes || t("upd.fallbackNotes")}
          </p>
        )}
      </div>

      <div className="update-actions">
        <div className="update-primary-row">
          <button
            type="button"
            className="primary-btn update-download-btn"
            onClick={() => void handleOpen(updateInfo.downloadUrl)}
          >
            <Download size={16} />
            {t("upd.download")}
          </button>
          <button
            type="button"
            className="secondary-btn update-later-btn"
            onClick={() => closeUpdateModal(false)}
          >
            {t("upd.later")}
          </button>
        </div>

        <div className="update-secondary-row">
          <button
            type="button"
            className="ghost-btn"
            onClick={() => void handleOpen(updateInfo.releaseUrl)}
          >
            <ExternalLink size={14} />
            {t("upd.viewGithub")}
          </button>
          <button
            type="button"
            className="ghost-btn"
            onClick={() => closeUpdateModal(true)}
          >
            {t("upd.skipVersion")}
          </button>
        </div>
      </div>
    </dialog>
  );
}
