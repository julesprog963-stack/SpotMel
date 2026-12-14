import { useCallback, useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { translate } from "../i18n";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type {
  BackupImportSummary,
  GoogleSyncStatus,
  PlayerStateSnapshot,
} from "../types";
import {
  cloudBackupApi,
  finalizeGoogleConnection,
  LAST_REMOTE_MOD_KEY,
  rememberRemoteModified,
} from "../utils/cloudBackupApi";

export function CloudSyncAgent() {
  const initialized = useSpotMelStore((s) => s.initialized);
  const networkOffline = useSpotMelStore((s) => s.networkOffline);
  const offlineMode = useSpotMelStore((s) => s.settings?.offlineMode ?? false);
  const connected = useSpotMelStore((s) => Boolean(s.googleSyncStatus?.connected));
  const currentPage = useSpotMelStore(
    (s) => s.history[s.historyIndex]?.page ?? "home",
  );

  const inFlightRef = useRef(false);
  const dirtyRef = useRef(false);
  const rerunPendingRef = useRef(false);
  const lastUploadMsRef = useRef(0);
  const debounceTimerRef = useRef<number | null>(null);
  const lastTrackKeyRef = useRef<string | null>(null);
  const prevPageRef = useRef<string>(currentPage);
  const bootSyncedRef = useRef(false);
  const scheduleUploadRef = useRef<(delayMs?: number) => void>(() => {});

  const runSilentUpload = useCallback(async (force = false) => {
    const st = useSpotMelStore.getState();
    if (!st.googleSyncStatus?.connected || st.networkOffline || st.settings?.offlineMode) {
      return;
    }
    if (inFlightRef.current) {
      dirtyRef.current = true;
      rerunPendingRef.current = true;
      return;
    }
    const MIN_UPLOAD_INTERVAL_MS = 4_000;
    const now = Date.now();
    const elapsed = now - lastUploadMsRef.current;
    if (!force && elapsed < MIN_UPLOAD_INTERVAL_MS) {
      dirtyRef.current = true;
      if (debounceTimerRef.current != null) {
        window.clearTimeout(debounceTimerRef.current);
      }
      debounceTimerRef.current = window.setTimeout(() => {
        debounceTimerRef.current = null;
        void runSilentUpload(false);
      }, MIN_UPLOAD_INTERVAL_MS - elapsed + 200);
      return;
    }
    inFlightRef.current = true;
    dirtyRef.current = false;
    rerunPendingRef.current = false;
    try {
      const updated = await cloudBackupApi.backupToGoogleDrive();
      lastUploadMsRef.current = Date.now();
      rememberRemoteModified(updated.remoteModifiedAt);
      useSpotMelStore.getState().setGoogleSyncStatus(updated);
    } catch {
      dirtyRef.current = true;
    } finally {
      inFlightRef.current = false;
      if (rerunPendingRef.current || dirtyRef.current) {
        rerunPendingRef.current = false;
        scheduleUploadRef.current(1_000);
      }
    }
  }, []);

  const scheduleAutoUpload = useCallback(
    (delayMs = 2_000) => {
      const st = useSpotMelStore.getState();
      if (!st.googleSyncStatus?.connected || st.networkOffline || st.settings?.offlineMode) {
        return;
      }
      dirtyRef.current = true;
      if (debounceTimerRef.current != null) {
        window.clearTimeout(debounceTimerRef.current);
      }
      debounceTimerRef.current = window.setTimeout(() => {
        debounceTimerRef.current = null;
        void runSilentUpload(false);
      }, delayMs);
    },
    [runSilentUpload],
  );
  scheduleUploadRef.current = scheduleAutoUpload;

  useEffect(() => {
    void cloudBackupApi
      .getGoogleSyncStatus(false)
      .then((status) => {
        const st = useSpotMelStore.getState();
        st.setGoogleSyncStatus(status);
        if (status.connected && !st.welcomeDone) {
          st.completeWelcome();
        }
      })
      .catch(() => {});

    const unsubs: Array<() => void> = [];

    void listen<string>("google-auth-token", async (e) => {
      try {
        const initial = await cloudBackupApi.completeGoogleToken(e.payload);
        bootSyncedRef.current = true;
        const { status, restored } = await finalizeGoogleConnection(initial);
        lastUploadMsRef.current = Date.now();
        const st = useSpotMelStore.getState();
        st.setGoogleSyncStatus(status);
        if (!st.welcomeDone) {
          st.completeWelcome();
        }
        st.showToast(
          restored
            ? translate(st.language, "welcome.restoredLoginToast")
            : translate(st.language, "sync.connectedToast", {
                email: status.email || "Google",
              }),
        );
      } catch (err) {
        useSpotMelStore.getState().showToast(String(err));
      }
    }).then((fn) => unsubs.push(fn));

    void listen<string>("google-auth-error", (e) => {
      if (e.payload && e.payload !== "NEEDS_INTERACTION") {
        useSpotMelStore.getState().showToast(e.payload);
      }
    }).then((fn) => unsubs.push(fn));

    void listen<GoogleSyncStatus>("google-sync-updated", (e) => {
      useSpotMelStore.getState().setGoogleSyncStatus(e.payload);
    }).then((fn) => unsubs.push(fn));

    void listen<BackupImportSummary>("cloud-backup-restored", async () => {
      try {
        const freshSettings = await api.getSettings();
        useSpotMelStore.setState({
          settings: freshSettings,
          themeStyle: freshSettings.themeStyle,
        });
        if (typeof document !== "undefined") {
          document.documentElement.dataset.theme = freshSettings.themeStyle;
        }
        try {
          localStorage.setItem("spotmel-theme", freshSettings.themeStyle);
        } catch {
          // ignore
        }
      } catch {
        // ignore
      }
      void useSpotMelStore.getState().refreshLibrary();
      void useSpotMelStore.getState().refreshHome();
    }).then((fn) => unsubs.push(fn));

    void listen("likes-updated", () => scheduleAutoUpload(1000)).then((fn) =>
      unsubs.push(fn),
    );
    void listen("playlists-updated", () => scheduleAutoUpload(1000)).then((fn) =>
      unsubs.push(fn),
    );
    void listen("playlist-updated", () => scheduleAutoUpload(1200)).then((fn) =>
      unsubs.push(fn),
    );
    void listen("spotify-hydrated", async () => {
      try {
        const freshSettings = await api.getSettings();
        useSpotMelStore.setState({ settings: freshSettings });
      } catch {
        // ignore
      }
      void useSpotMelStore.getState().refreshLibrary();
      void useSpotMelStore.getState().refreshHome();
      scheduleAutoUpload(1200);
    }).then((fn) => unsubs.push(fn));
    void listen<PlayerStateSnapshot>("player-state", (e) => {
      const tr = e.payload?.currentTrack;
      const key = tr ? `${tr.provider}:${tr.id}` : null;
      if (key && key !== lastTrackKeyRef.current) {
        lastTrackKeyRef.current = key;
        scheduleAutoUpload(12_000);
      }
    }).then((fn) => unsubs.push(fn));

    const flushImmediate = () => {
      if (dirtyRef.current || debounceTimerRef.current != null) {
        if (debounceTimerRef.current != null) {
          window.clearTimeout(debounceTimerRef.current);
          debounceTimerRef.current = null;
        }
        void runSilentUpload(true);
      }
    };
    const onBackground = () => {
      if (document.visibilityState === "hidden") {
        flushImmediate();
      }
    };
    document.addEventListener("visibilitychange", onBackground);
    window.addEventListener("pagehide", flushImmediate);
    window.addEventListener("spotmel-pause", flushImmediate);

    return () => {
      for (const unsub of unsubs) unsub();
      document.removeEventListener("visibilitychange", onBackground);
      window.removeEventListener("pagehide", flushImmediate);
      window.removeEventListener("spotmel-pause", flushImmediate);
      if (debounceTimerRef.current != null) {
        window.clearTimeout(debounceTimerRef.current);
      }
    };
  }, [runSilentUpload, scheduleAutoUpload]);

  // Flush profile / preference edits automatically when navigating out of Profile or Settings
  useEffect(() => {
    const prev = prevPageRef.current;
    prevPageRef.current = currentPage;
    if (connected && prev !== currentPage && (prev === "profile" || prev === "settings")) {
      scheduleAutoUpload(4000);
    }
  }, [currentPage, connected, scheduleAutoUpload]);

  // Initial automatic two-way sync on startup when connected & online
  useEffect(() => {
    if (!initialized || networkOffline || offlineMode || !connected || bootSyncedRef.current) {
      return;
    }
    bootSyncedRef.current = true;

    const timer = window.setTimeout(async () => {
      try {
        const status = await cloudBackupApi.getGoogleSyncStatus(true);
        useSpotMelStore.getState().setGoogleSyncStatus(status);
        if (!status.connected) return;

        let lastSeenMod: string | null = null;
        try {
          lastSeenMod = localStorage.getItem(LAST_REMOTE_MOD_KEY);
        } catch {
          // ignore
        }

        const remoteChanged =
          status.hasRemoteBackup &&
          status.remoteModifiedAt != null &&
          status.remoteModifiedAt !== lastSeenMod;

        if (remoteChanged) {
          await cloudBackupApi.restoreFromGoogleDrive();
        }
        await runSilentUpload(true);
      } catch {
        // Silent background sync never interrupts UI
      }
    }, 2500);

    return () => window.clearTimeout(timer);
  }, [initialized, networkOffline, offlineMode, connected, runSilentUpload]);

  return null;
}
