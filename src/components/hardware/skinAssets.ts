import walkmanArt from "../../assets/skins/walkman.webp";
import atomicArt from "../../assets/skins/atomic.webp";
import gameboyArt from "../../assets/skins/gameboy.webp";
import classicArt from "../../assets/skins/classic.webp";
import cyberArt from "../../assets/skins/cyber.webp";
import cassetteArt from "../../assets/skins/cassette.webp";
import minimalArt from "../../assets/skins/minimal.webp";
import titaniumArt from "../../assets/skins/titanium.webp";
import walkmanLikedArt from "../../assets/skins/walkman_liked.webp";
import atomicLikedArt from "../../assets/skins/atomic_liked.webp";
import gameboyLikedArt from "../../assets/skins/gameboy_liked.webp";
import classicLikedArt from "../../assets/skins/classic_liked.webp";
import cyberLikedArt from "../../assets/skins/cyber_liked.webp";
import cassetteLikedArt from "../../assets/skins/cassette_liked.webp";
import minimalLikedArt from "../../assets/skins/minimal_liked.webp";
import titaniumLikedArt from "../../assets/skins/titanium_liked.webp";
import rawLayouts from "./skinLayouts.json";
import type { Mp3SkinId } from "../../types";

export interface PctRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface SkinLayout {
  aspectRatio: number;
  // Radius is a percentage of the full artwork width.
  screen: PctRect & { radius: number };
  estilo: PctRect;
  back: PctRect;
  option: PctRect;
  wheel: PctRect & { centerPct: number };
  micro: {
    home: PctRect;
    lyrics: PctRect;
    like: PctRect;
    scene: PctRect;
    src: PctRect;
  };
}

export const SKIN_ARTWORK: Record<Mp3SkinId, string> = {
  walkman: walkmanArt,
  atomic: atomicArt,
  gameboy: gameboyArt,
  classic: classicArt,
  cyber: cyberArt,
  cassette: cassetteArt,
  minimal: minimalArt,
  titanium: titaniumArt,
};

export const SKIN_ARTWORK_LIKED: Record<Mp3SkinId, string> = {
  walkman: walkmanLikedArt,
  atomic: atomicLikedArt,
  gameboy: gameboyLikedArt,
  classic: classicLikedArt,
  cyber: cyberLikedArt,
  cassette: cassetteLikedArt,
  minimal: minimalLikedArt,
  titanium: titaniumLikedArt,
};

export const SKIN_LAYOUTS = rawLayouts as Record<Mp3SkinId, SkinLayout>;

export interface SkinPalette {
  accent: string;
  onAccent: string;
  wheelAccent: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  isLightScreen?: boolean;
  centerIconColor: string;
  likeIconOff: string;
}

export const SKIN_PALETTES: Record<Mp3SkinId, SkinPalette> = {
  gameboy: {
    accent: "#0f380f",
    onAccent: "#9bbc0f",
    wheelAccent: "#9bbc0f",
    textPrimary: "#0f380f",
    textSecondary: "#1c4a1c",
    textMuted: "#306230",
    isLightScreen: true,
    centerIconColor: "#f3f4f6",
    likeIconOff: "#d1d5db",
  },
  cyber: {
    accent: "#22d3ee",
    onAccent: "#04161e",
    wheelAccent: "#22d3ee",
    textPrimary: "#f8fafc",
    textSecondary: "#cbd5e1",
    textMuted: "#94a3b8",
    centerIconColor: "#22d3ee",
    likeIconOff: "#94a3b8",
  },
  walkman: {
    accent: "#7fb3e6",
    onAccent: "#071019",
    wheelAccent: "#7fb3e6",
    textPrimary: "#f8fafc",
    textSecondary: "#cbd5e1",
    textMuted: "#94a3b8",
    centerIconColor: "#93c5fd",
    likeIconOff: "#94a3b8",
  },
  minimal: {
    accent: "#f8fafc",
    onAccent: "#0f172a",
    wheelAccent: "#f8fafc",
    textPrimary: "#f8fafc",
    textSecondary: "#cbd5e1",
    textMuted: "#94a3b8",
    centerIconColor: "#f8fafc",
    likeIconOff: "#e2e8f0",
  },
  atomic: {
    accent: "#c084fc",
    onAccent: "#18092c",
    wheelAccent: "#c084fc",
    textPrimary: "#f8fafc",
    textSecondary: "#d8b4fe",
    textMuted: "#a78bfa",
    centerIconColor: "#c084fc",
    likeIconOff: "#c4b5fd",
  },
  classic: {
    accent: "#4f86f7",
    onAccent: "#f8fafc",
    wheelAccent: "#4f86f7",
    textPrimary: "#f8fafc",
    textSecondary: "#cbd5e1",
    textMuted: "#94a3b8",
    centerIconColor: "#334155",
    likeIconOff: "#334155",
  },
  cassette: {
    accent: "#f59e0b",
    onAccent: "#1a1004",
    wheelAccent: "#f59e0b",
    textPrimary: "#fef3c7",
    textSecondary: "#e5c99b",
    textMuted: "#b7996a",
    centerIconColor: "#fbbf24",
    likeIconOff: "#d6b88d",
  },
  titanium: {
    accent: "#e8b84b",
    onAccent: "#1c1303",
    wheelAccent: "#e8b84b",
    textPrimary: "#faf5ea",
    textSecondary: "#d6cdbd",
    textMuted: "#a89d8a",
    centerIconColor: "#f6d67a",
    likeIconOff: "#d6cdbd",
  },
};
