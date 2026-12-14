import { useEffect, useState } from "react";
import { Cloud, LogOut } from "lucide-react";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import {
  cloudBackupApi,
  finalizeGoogleConnection,
  formatSyncTimestamp,
} from "../utils/cloudBackupApi";

export function ProfileCloudBadge() {
  const { t } = useT();
  const status = useSpotMelStore((s) => s.googleSyncStatus);
  const navigate = useSpotMelStore((s) => s.navigate);

  const connected = Boolean(status?.connected);
  const label = connected ? t("sync.profileSynced") : t("sync.profileLocalOnly");

  return (
    <button
      type="button"
      className="profile-cloud-pill"
      data-synced={connected}
      title={status?.email || label}
      onClick={() => navigate({ page: "settings" })}
    >
      <Cloud size={13} />
      <span>{label}</span>
    </button>
  );
}

export function GoogleDriveSettingsSection() {
  const { t, language } = useT();
  const status = useSpotMelStore((s) => s.googleSyncStatus);
  const setGoogleSyncStatus = useSpotMelStore((s) => s.setGoogleSyncStatus);
  const showToast = useSpotMelStore((s) => s.showToast);

  const [connecting, setConnecting] = useState(false);

  useEffect(() => {
    void cloudBackupApi
      .getGoogleSyncStatus(false)
      .then((res) => setGoogleSyncStatus(res))
      .catch(() => {});
  }, [setGoogleSyncStatus]);

  const handleConnect = async () => {
    setConnecting(true);
    try {
      const desktopRes = await cloudBackupApi.startGoogleLogin();
      if (desktopRes) {
        const { status: finalStatus, restored } = await finalizeGoogleConnection(desktopRes);
        setGoogleSyncStatus(finalStatus);
        showToast(
          restored
            ? t("welcome.restoredLoginToast")
            : t("sync.connectedToast", {
                email: finalStatus.email || "Google",
              }),
        );
      }
    } catch (e) {
      showToast(String(e));
    } finally {
      setConnecting(false);
    }
  };

  const handleDisconnect = async () => {
    try {
      await cloudBackupApi.logoutGoogle();
      const fresh = await cloudBackupApi.getGoogleSyncStatus(false);
      setGoogleSyncStatus(fresh);
      showToast(t("sync.disconnectedToast"));
    } catch (e) {
      showToast(String(e));
    }
  };

  const connected = Boolean(status?.connected);
  const lastSyncFormatted = formatSyncTimestamp(status?.lastSyncAt, language);

  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <span className="settings-icon-badge">
          <Cloud size={18} />
        </span>
        <div>
          <h2>{t("sync.title")}</h2>
          <p>{t("sync.desc")}</p>
        </div>
      </div>

      {!connected ? (
        <div className="cloud-sync-card">
          <div className="cloud-status-row">
            <span className="settings-links-badge" data-active={false}>
              {t("sync.badgeOff")}
            </span>
          </div>
          <button
            type="button"
            className="primary-btn cloud-sync-primary"
            disabled={connecting}
            onClick={() => void handleConnect()}
          >
            <Cloud size={16} />
            {connecting ? t("sync.connectingBtn") : t("sync.connectBtn")}
          </button>
        </div>
      ) : (
        <div className="cloud-sync-card">
          <div className="cloud-status-row">
            <span className="settings-links-badge" data-active={true}>
              {t("sync.autoActive")}
            </span>
          </div>
          <div className="cloud-account-row">
            <div className="cloud-account-avatar">
              {status?.avatarUrl ? (
                <img src={status.avatarUrl} alt={status.name || status.email || "Google"} />
              ) : (
                <span>{(status?.name || status?.email || "G").slice(0, 1).toUpperCase()}</span>
              )}
            </div>
            <div className="cloud-account-meta">
              <strong>{status?.name || status?.email}</strong>
              {status?.email && <span>{status.email}</span>}
              <span className="cloud-sync-timestamp">
                {lastSyncFormatted
                  ? t("sync.lastSyncLabel", { time: lastSyncFormatted })
                  : t("sync.syncingInitial")}
              </span>
            </div>
            <button
              type="button"
              className="ghost-danger-btn cloud-disconnect-btn"
              onClick={() => void handleDisconnect()}
            >
              <LogOut size={14} /> {t("sync.disconnectBtn")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
