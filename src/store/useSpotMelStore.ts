import { useCallback } from "react";
import { create } from "zustand";
import { translate, type I18nKey } from "../i18n";
import { createLibrarySlice } from "./librarySlice";
import { APP_VERSION, readInitialStorePrefs } from "./persistence";
import { createSceneSlice } from "./sceneSlice";
import type { SpotMelStore } from "./types";
import { createUiSlice } from "./uiSlice";

export { APP_VERSION };
export type {
  DragPayload,
  LibraryFilter,
  PixelSceneId,
  PixelSceneThemeId,
  RightPanelTab,
  RouteView,
  SceneIntensity,
} from "./types";

const initialPrefs = readInitialStorePrefs();

export const useSpotMelStore = create<SpotMelStore>((set, get) => ({
  ...createSceneSlice(set, get, initialPrefs),
  ...createLibrarySlice(set, get, initialPrefs),
  ...createUiSlice(set, get, initialPrefs),
}));

export function useT() {
  const language = useSpotMelStore((s) => s.language);
  const t = useCallback(
    (key: I18nKey, vars?: Record<string, string | number>) => translate(language, key, vars),
    [language],
  );
  return { t, language };
}
