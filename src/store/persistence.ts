import {
  parseLanguagePref,
  resolveLanguage,
  type LanguagePref,
  type ResolvedLanguage,
} from "../i18n";
import type { Mp3SkinId, PlayerMode, ThemeStyle, UpdateInfo } from "../types";
import { DEFAULT_CUSTOM_GROUP_ID } from "../utils/customBackgrounds";
import type { PixelSceneId, PixelSceneThemeId } from "./types";

export const APP_VERSION = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "1.0.18";

export function applyThemeDom(style: ThemeStyle) {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = style;
  }
  try {
    localStorage.setItem("spotmel-theme", style);
  } catch {
    // ignore
  }
}

export async function withTimeout<T>(promise: Promise<T>, ms: number, fallback: T): Promise<T> {
  return await Promise.race([
    promise,
    new Promise<T>((resolve) => window.setTimeout(() => resolve(fallback), ms)),
  ]);
}

function parseSemverTuple(raw: string): [number, number, number] | null {
  const clean = raw.trim().replace(/^[vV]/, "").split(/[-+]/)[0] ?? "";
  const parts = clean.split(".");
  const major = Number.parseInt(parts[0] ?? "", 10);
  const minor = Number.parseInt(parts[1] ?? "0", 10);
  const patch = Number.parseInt(parts[2] ?? "0", 10);
  if (!Number.isFinite(major) || !Number.isFinite(minor) || !Number.isFinite(patch)) {
    return null;
  }
  return [major, minor, patch];
}

function isNewerSemver(current: string, latest: string): boolean {
  const c = parseSemverTuple(current);
  const l = parseSemverTuple(latest);
  if (!c || !l) return false;
  if (l[0] !== c[0]) return l[0] > c[0];
  if (l[1] !== c[1]) return l[1] > c[1];
  return l[2] > c[2];
}

export function readCachedPendingUpdate(): UpdateInfo | null {
  try {
    const raw = localStorage.getItem("spotmel-cached-update");
    if (!raw) return null;
    const info = JSON.parse(raw) as UpdateInfo;
    if (!info || !info.latestVersion || !isNewerSemver(APP_VERSION, info.latestVersion)) {
      localStorage.removeItem("spotmel-cached-update");
      return null;
    }
    const dismissed = localStorage.getItem("spotmel-dismissed-update");
    if (dismissed === info.latestVersion) return null;
    return {
      ...info,
      currentVersion: APP_VERSION,
      hasUpdate: true,
    };
  } catch {
    return null;
  }
}

const VALID_THEMES: ThemeStyle[] = [
  "blue",
  "pink",
  "emerald",
  "amber",
  "violet",
  "silver",
  "crimson",
  "cyan",
  "coral",
  "lime",
  "indigo",
  "rosegold",
];

const VALID_SKINS: Mp3SkinId[] = [
  "walkman",
  "atomic",
  "gameboy",
  "classic",
  "cyber",
  "cassette",
  "minimal",
  "titanium",
];

const VALID_SCENE_IDS: PixelSceneId[] = [
  "auto",
  "lake",
  "rain",
  "mountains",
  "station",
  "lighthouse",
  "rooftop",
  "club_laser",
  "club_dj",
  "club_bar",
  "club_rooftop",
  "club_arcade",
  "club_alley",
  "beach_sunset",
  "beach_bonfire",
  "beach_pier",
  "beach_palapa",
  "beach_biolum",
  "beach_boardwalk",
  "folk_plaza",
  "folk_altar",
  "folk_callejon",
  "folk_trajinera",
  "folk_hacienda",
  "folk_feria",
];

const VALID_SCENE_THEMES: PixelSceneThemeId[] = [
  "nocturno",
  "antros",
  "playero",
  "folkloriko",
  "custom",
];

export function parseTheme(raw: string | null | undefined): ThemeStyle {
  return VALID_THEMES.includes(raw as ThemeStyle) ? (raw as ThemeStyle) : "blue";
}

function isValidPixelScene(raw: string | null): raw is PixelSceneId {
  if (!raw) return false;
  return (
    VALID_SCENE_IDS.includes(raw as PixelSceneId) ||
    raw.startsWith("custom:") ||
    raw.startsWith("custom-screen:") ||
    raw.startsWith("custom-slide:")
  );
}

export interface InitialStorePrefs {
  initialTheme: ThemeStyle;
  initialSkin: Mp3SkinId;
  initialCustomGroupId: string;
  initialSlideSec: number;
  initialScene: PixelSceneId;
  initialSceneTheme: PixelSceneThemeId;
  initialPlayerMode: PlayerMode;
  savedLangPref: LanguagePref;
  initialLanguage: ResolvedLanguage;
  initialSceneOpacity: number;
  initialWelcomeDone: boolean;
}

export function readInitialStorePrefs(): InitialStorePrefs {
  const hasWin = typeof window !== "undefined";
  const initialTheme: ThemeStyle = hasWin
    ? parseTheme(localStorage.getItem("spotmel-theme"))
    : "blue";
  applyThemeDom(initialTheme);

  const savedSkin = hasWin ? localStorage.getItem("spotmel-mp3-skin") : null;
  const initialSkin: Mp3SkinId = VALID_SKINS.includes(savedSkin as Mp3SkinId)
    ? (savedSkin as Mp3SkinId)
    : "walkman";

  const savedCustomGroupId = hasWin ? localStorage.getItem("spotmel-custom-group") : null;
  const initialCustomGroupId =
    savedCustomGroupId && savedCustomGroupId.trim()
      ? savedCustomGroupId.trim()
      : DEFAULT_CUSTOM_GROUP_ID;

  const savedSlideSecRaw = hasWin ? localStorage.getItem("spotmel-custom-slide-sec") : null;
  const initialSlideSec =
    savedSlideSecRaw !== null && !Number.isNaN(Number(savedSlideSecRaw))
      ? Math.max(5, Math.min(120, Math.round(Number(savedSlideSecRaw))))
      : 12;

  const savedScene = hasWin ? localStorage.getItem("spotmel-pixel-scene") : null;
  const initialScene: PixelSceneId = isValidPixelScene(savedScene) ? savedScene : "auto";

  const savedSceneTheme = hasWin ? localStorage.getItem("spotmel-scene-theme") : null;
  const initialSceneTheme: PixelSceneThemeId = VALID_SCENE_THEMES.includes(
    savedSceneTheme as PixelSceneThemeId,
  )
    ? (savedSceneTheme as PixelSceneThemeId)
    : "nocturno";

  const savedPlayerMode = hasWin ? localStorage.getItem("spotmel-player-mode") : null;
  const initialPlayerMode: PlayerMode = savedPlayerMode === "spotify" ? "spotify" : "mp3";

  const savedLangPref = hasWin
    ? parseLanguagePref(localStorage.getItem("spotmel-language"))
    : "auto";
  const initialLanguage: ResolvedLanguage = resolveLanguage(savedLangPref);
  if (typeof document !== "undefined") {
    document.documentElement.lang = initialLanguage;
  }

  const savedOpacityRaw = hasWin ? localStorage.getItem("spotmel-scene-opacity") : null;
  const savedIntensityLegacy = hasWin ? localStorage.getItem("spotmel-scene-intensity") : null;
  const initialSceneOpacity: number =
    savedOpacityRaw !== null && !Number.isNaN(Number(savedOpacityRaw))
      ? Math.max(0, Math.min(100, Math.round(Number(savedOpacityRaw))))
      : savedIntensityLegacy === "low"
        ? 28
        : savedIntensityLegacy === "high"
          ? 88
          : 55;

  let initialWelcomeDone = false;
  if (hasWin) {
    try {
      initialWelcomeDone = localStorage.getItem("spotmel-welcome-done-v1") === "1";
    } catch {
      initialWelcomeDone = false;
    }
  }

  return {
    initialTheme,
    initialSkin,
    initialCustomGroupId,
    initialSlideSec,
    initialScene,
    initialSceneTheme,
    initialPlayerMode,
    savedLangPref,
    initialLanguage,
    initialSceneOpacity,
    initialWelcomeDone,
  };
}
