import { invoke } from "@tauri-apps/api/core";
import type { BackupImportSummary, GoogleSyncStatus } from "../types";

export const LAST_REMOTE_MOD_KEY = "spotmel-remote-mod";

export const cloudBackupApi = {
  getGoogleSyncStatus: (checkRemote = false) =>
    invoke<GoogleSyncStatus>("get_google_sync_status", { checkRemote }),

  startGoogleLogin: () => invoke<GoogleSyncStatus | null>("start_google_login"),

  completeGoogleToken: (accessToken?: string) =>
    invoke<GoogleSyncStatus>("complete_google_token", { accessToken: accessToken ?? null }),

  logoutGoogle: () => invoke<void>("logout_google"),

  backupToGoogleDrive: () => invoke<GoogleSyncStatus>("backup_to_google_drive"),

  restoreFromGoogleDrive: () =>
    invoke<BackupImportSummary>("restore_from_google_drive"),
};

export function rememberRemoteModified(modifiedAt: string | null | undefined) {
  try {
    if (modifiedAt) {
      localStorage.setItem(LAST_REMOTE_MOD_KEY, modifiedAt);
    }
  } catch {
    // ignore
  }
}

export async function finalizeGoogleConnection(
  initialStatus: GoogleSyncStatus,
): Promise<{ status: GoogleSyncStatus; restored: boolean }> {
  let restored = false;
  if (initialStatus.hasRemoteBackup) {
    try {
      await cloudBackupApi.restoreFromGoogleDrive();
      restored = true;
    } catch {
      // Keep local data intact if remote read fails
    }
  }
  try {
    const uploaded = await cloudBackupApi.backupToGoogleDrive();
    rememberRemoteModified(uploaded.remoteModifiedAt);
    return { status: uploaded, restored };
  } catch {
    return { status: initialStatus, restored };
  }
}

export function formatSyncTimestamp(
  unixSecs: number | string | null | undefined,
  lang: "es" | "en",
): string | null {
  if (unixSecs == null) return null;
  const date =
    typeof unixSecs === "number"
      ? new Date(unixSecs * 1000)
      : new Date(unixSecs);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(lang === "en" ? "en-US" : "es-MX", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(date);
}
