import { api } from "../api";
import { resolveLanguage, translate } from "../i18n";
import type { ThemeStyle } from "../types";
import {
  createCustomBackgroundGroupRecord,
  DEFAULT_CUSTOM_GROUP_ID,
  deleteCustomBackgroundGroupRecord,
  deleteCustomBackgroundRecord,
  revokeCustomBackgroundUrl,
  saveCustomBackgroundFiles,
} from "../utils/customBackgrounds";
import { applyThemeDom, type InitialStorePrefs } from "./persistence";
import type { PixelSceneId, PixelSceneThemeId, SpotMelStore, StoreGet, StoreSet } from "./types";

type SceneSliceKeys =
  | "pixelScene"
  | "sceneTheme"
  | "sceneOpacity"
  | "customGroups"
  | "customBackgrounds"
  | "activeCustomGroupId"
  | "customSlideIntervalSec"
  | "playerMode"
  | "mp3Skin"
  | "themeStyle"
  | "languagePref"
  | "language"
  | "networkOffline"
  | "setPixelScene"
  | "setSceneTheme"
  | "setSceneOpacity"
  | "setActiveCustomGroupId"
  | "setCustomSlideIntervalSec"
  | "createCustomGroup"
  | "deleteCustomGroup"
  | "uploadCustomBackgrounds"
  | "removeCustomBackground"
  | "setPlayerMode"
  | "setMp3Skin"
  | "setThemeStyle"
  | "toggleThemeStyle"
  | "setLanguagePref"
  | "setNetworkOffline";

export function createSceneSlice(
  set: StoreSet,
  get: StoreGet,
  prefs: InitialStorePrefs,
): Pick<SpotMelStore, SceneSliceKeys> {
  return {
    pixelScene: prefs.initialScene,
    sceneTheme: prefs.initialSceneTheme,
    sceneOpacity: prefs.initialSceneOpacity,
    customGroups: [],
    customBackgrounds: [],
    activeCustomGroupId: prefs.initialCustomGroupId,
    customSlideIntervalSec: prefs.initialSlideSec,
    playerMode: prefs.initialPlayerMode,
    mp3Skin: prefs.initialSkin,
    themeStyle: prefs.initialTheme,
    languagePref: prefs.savedLangPref,
    language: prefs.initialLanguage,
    networkOffline: typeof navigator !== "undefined" ? !navigator.onLine : false,

    setPixelScene: (pixelScene) => {
      try {
        localStorage.setItem("spotmel-pixel-scene", pixelScene);
      } catch {
        // ignore
      }
      set({ pixelScene });
      void api.recordUsageEvent("scene", pixelScene).catch(() => {});
    },

    setSceneTheme: (sceneTheme) => {
      try {
        localStorage.setItem("spotmel-scene-theme", sceneTheme);
      } catch {
        // ignore
      }
      set({ sceneTheme });
    },

    setSceneOpacity: (raw) => {
      const sceneOpacity = Math.max(0, Math.min(100, Math.round(raw)));
      try {
        localStorage.setItem("spotmel-scene-opacity", String(sceneOpacity));
      } catch {
        // ignore
      }
      set({ sceneOpacity });
    },

    setActiveCustomGroupId: (activeCustomGroupId) => {
      const clean = activeCustomGroupId.trim() || DEFAULT_CUSTOM_GROUP_ID;
      try {
        localStorage.setItem("spotmel-custom-group", clean);
      } catch {
        // ignore
      }
      set({ activeCustomGroupId: clean });
    },

    setCustomSlideIntervalSec: (raw) => {
      const customSlideIntervalSec = Math.max(5, Math.min(120, Math.round(raw)));
      try {
        localStorage.setItem("spotmel-custom-slide-sec", String(customSlideIntervalSec));
      } catch {
        // ignore
      }
      set({ customSlideIntervalSec });
    },

    createCustomGroup: async (name) => {
      const group = await createCustomBackgroundGroupRecord(name);
      const nextGroups = [...get().customGroups, group];
      try {
        localStorage.setItem("spotmel-custom-group", group.id);
      } catch {
        // ignore
      }
      set({ customGroups: nextGroups, activeCustomGroupId: group.id });
      return group;
    },

    deleteCustomGroup: async (groupId) => {
      if (!groupId || groupId === DEFAULT_CUSTOM_GROUP_ID) return;
      await deleteCustomBackgroundGroupRecord(groupId);
      const removedItems = get().customBackgrounds.filter((b) => b.groupId === groupId);
      for (const item of removedItems) {
        revokeCustomBackgroundUrl(item.url);
      }
      const remainingItems = get().customBackgrounds.filter((b) => b.groupId !== groupId);
      const remainingGroups = get().customGroups.filter((g) => g.id !== groupId);
      const curScene = get().pixelScene;
      const removedIds = new Set(removedItems.map((b) => b.id));
      const affectedScene =
        curScene === `custom-screen:${groupId}` ||
        curScene === `custom-slide:${groupId}` ||
        (curScene.startsWith("custom:") && removedIds.has(curScene.slice("custom:".length)));

      const nextActiveGroup =
        get().activeCustomGroupId === groupId ? DEFAULT_CUSTOM_GROUP_ID : get().activeCustomGroupId;
      try {
        localStorage.setItem("spotmel-custom-group", nextActiveGroup);
      } catch {
        // ignore
      }

      if (affectedScene) {
        try {
          localStorage.setItem("spotmel-pixel-scene", "auto");
          localStorage.setItem("spotmel-scene-theme", "nocturno");
        } catch {
          // ignore
        }
        set({
          customGroups: remainingGroups,
          customBackgrounds: remainingItems,
          activeCustomGroupId: nextActiveGroup,
          pixelScene: "auto",
          sceneTheme: "nocturno",
        });
        return;
      }

      set({
        customGroups: remainingGroups,
        customBackgrounds: remainingItems,
        activeCustomGroupId: nextActiveGroup,
      });
    },

    uploadCustomBackgrounds: async (files, groupId) => {
      const targetGroupId = groupId || get().activeCustomGroupId || DEFAULT_CUSTOM_GROUP_ID;
      const added = await saveCustomBackgroundFiles(files, targetGroupId);
      const nextList = [...added, ...get().customBackgrounds];
      const curScene = get().pixelScene;
      const keepGroupMode =
        curScene === `custom-screen:${targetGroupId}` ||
        curScene === `custom-slide:${targetGroupId}`;
      const nextScene: PixelSceneId = keepGroupMode ? curScene : `custom:${added[0].id}`;
      try {
        localStorage.setItem("spotmel-scene-theme", "custom");
        localStorage.setItem("spotmel-custom-group", targetGroupId);
        localStorage.setItem("spotmel-pixel-scene", nextScene);
      } catch {
        // ignore
      }
      set({
        customBackgrounds: nextList,
        sceneTheme: "custom",
        activeCustomGroupId: targetGroupId,
        pixelScene: nextScene,
      });
      return added.length;
    },

    removeCustomBackground: async (id) => {
      await deleteCustomBackgroundRecord(id);
      const current = get().customBackgrounds;
      const removed = current.find((item) => item.id === id);
      if (removed) {
        revokeCustomBackgroundUrl(removed.url);
      }
      const remaining = current.filter((item) => item.id !== id);
      const curScene = get().pixelScene;
      const wasSelected = curScene === `custom:${id}`;
      const removedGroupId = removed?.groupId || DEFAULT_CUSTOM_GROUP_ID;
      const groupRemaining = remaining.filter((b) => b.groupId === removedGroupId);
      const wasGroupModeNowEmpty =
        (curScene === `custom-screen:${removedGroupId}` ||
          curScene === `custom-slide:${removedGroupId}` ||
          (curScene === "auto" && get().sceneTheme === "custom")) &&
        groupRemaining.length === 0;

      if (wasSelected) {
        const nextSameGroup = groupRemaining[0] ?? remaining[0];
        const fallbackScene: PixelSceneId = nextSameGroup ? `custom:${nextSameGroup.id}` : "auto";
        const fallbackTheme: PixelSceneThemeId = nextSameGroup ? "custom" : "nocturno";
        try {
          localStorage.setItem("spotmel-pixel-scene", fallbackScene);
          localStorage.setItem("spotmel-scene-theme", fallbackTheme);
        } catch {
          // ignore
        }
        set({
          customBackgrounds: remaining,
          pixelScene: fallbackScene,
          sceneTheme: fallbackTheme,
        });
        return;
      }

      if (wasGroupModeNowEmpty) {
        try {
          localStorage.setItem("spotmel-pixel-scene", "auto");
          localStorage.setItem("spotmel-scene-theme", "nocturno");
        } catch {
          // ignore
        }
        set({ customBackgrounds: remaining, pixelScene: "auto", sceneTheme: "nocturno" });
        return;
      }

      set({ customBackgrounds: remaining });
    },

    setPlayerMode: (playerMode) => {
      try {
        localStorage.setItem("spotmel-player-mode", playerMode);
      } catch {
        // ignore
      }
      set({ playerMode });
    },

    setMp3Skin: (mp3Skin) => {
      try {
        localStorage.setItem("spotmel-mp3-skin", mp3Skin);
      } catch {
        // ignore
      }
      set({ mp3Skin });
      void api.recordUsageEvent("mp3_skin", mp3Skin).catch(() => {});
    },

    setThemeStyle: async (themeStyle) => {
      applyThemeDom(themeStyle);
      set({ themeStyle });
      void api.recordUsageEvent("theme", themeStyle).catch(() => {});
      try {
        const updated = await api.updateSettings({ themeStyle });
        set({ settings: updated });
      } catch {
        // keep optimistic UI theme
      }
    },

    toggleThemeStyle: async () => {
      const next: ThemeStyle = get().themeStyle === "blue" ? "pink" : "blue";
      await get().setThemeStyle(next);
      const themeLabel = translate(get().language, "set.themeTitle");
      void themeLabel;
      get().showToast(
        get().language === "en"
          ? next === "blue"
            ? "Blue theme active"
            : "Pink theme active"
          : next === "blue"
            ? "Estilo Azul activado"
            : "Estilo Rosa activado",
      );
    },

    setLanguagePref: (languagePref) => {
      const language = resolveLanguage(languagePref);
      try {
        localStorage.setItem("spotmel-language", languagePref);
      } catch {
        // ignore
      }
      if (typeof document !== "undefined") {
        document.documentElement.lang = language;
      }
      set({ languagePref, language });
    },

    setNetworkOffline: (networkOffline) => set({ networkOffline }),
  };
}
