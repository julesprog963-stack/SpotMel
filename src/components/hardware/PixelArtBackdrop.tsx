import { useEffect, useRef, useState, type CSSProperties } from "react";
import lakeImg from "../../assets/scenes/lake.jpg";
import rainImg from "../../assets/scenes/rain.jpg";
import mountainsImg from "../../assets/scenes/mountains.jpg";
import stationImg from "../../assets/scenes/station.jpg";
import lighthouseImg from "../../assets/scenes/lighthouse.jpg";
import rooftopImg from "../../assets/scenes/rooftop.jpg";

import clubLaserImg from "../../assets/scenes/club_laser.webp";
import clubDjImg from "../../assets/scenes/club_dj.webp";
import clubBarImg from "../../assets/scenes/club_bar.webp";
import clubRooftopImg from "../../assets/scenes/club_rooftop.webp";
import clubArcadeImg from "../../assets/scenes/club_arcade.webp";
import clubAlleyImg from "../../assets/scenes/club_alley.webp";

import beachSunsetImg from "../../assets/scenes/beach_sunset.webp";
import beachBonfireImg from "../../assets/scenes/beach_bonfire.webp";
import beachPierImg from "../../assets/scenes/beach_pier.webp";
import beachPalapaImg from "../../assets/scenes/beach_palapa.webp";
import beachBiolumImg from "../../assets/scenes/beach_biolum.webp";
import beachBoardwalkImg from "../../assets/scenes/beach_boardwalk.webp";

import folkPlazaImg from "../../assets/scenes/folk_plaza.webp";
import folkAltarImg from "../../assets/scenes/folk_altar.webp";
import folkCallejonImg from "../../assets/scenes/folk_callejon.webp";
import folkTrajineraImg from "../../assets/scenes/folk_trajinera.webp";
import folkHaciendaImg from "../../assets/scenes/folk_hacienda.webp";
import folkFeriaImg from "../../assets/scenes/folk_feria.webp";

import {
  useSpotMelStore,
  type PixelSceneId,
  type PixelSceneThemeId,
} from "../../store/useSpotMelStore";

export type BuiltInPixelScene = Exclude<
  PixelSceneId,
  "auto" | `custom:${string}` | `custom-screen:${string}` | `custom-slide:${string}`
>;
export type ConcretePixelScene = BuiltInPixelScene;

export const PIXEL_SCENE_ASSETS: Record<BuiltInPixelScene, string> = {
  lake: lakeImg,
  rain: rainImg,
  mountains: mountainsImg,
  station: stationImg,
  lighthouse: lighthouseImg,
  rooftop: rooftopImg,
  club_laser: clubLaserImg,
  club_dj: clubDjImg,
  club_bar: clubBarImg,
  club_rooftop: clubRooftopImg,
  club_arcade: clubArcadeImg,
  club_alley: clubAlleyImg,
  beach_sunset: beachSunsetImg,
  beach_bonfire: beachBonfireImg,
  beach_pier: beachPierImg,
  beach_palapa: beachPalapaImg,
  beach_biolum: beachBiolumImg,
  beach_boardwalk: beachBoardwalkImg,
  folk_plaza: folkPlazaImg,
  folk_altar: folkAltarImg,
  folk_callejon: folkCallejonImg,
  folk_trajinera: folkTrajineraImg,
  folk_hacienda: folkHaciendaImg,
  folk_feria: folkFeriaImg,
};

const THEME_POOLS: Record<Exclude<PixelSceneThemeId, "custom">, BuiltInPixelScene[]> = {
  nocturno: ["lake", "rain", "station", "lighthouse", "mountains", "rooftop"],
  antros: ["club_laser", "club_dj", "club_bar", "club_rooftop", "club_arcade", "club_alley"],
  playero: ["beach_sunset", "beach_biolum", "beach_pier", "beach_bonfire", "beach_palapa", "beach_boardwalk"],
  folkloriko: ["folk_plaza", "folk_callejon", "folk_trajinera", "folk_altar", "folk_hacienda", "folk_feria"],
};

const PAGE_SLOTS: Record<string, number> = {
  home: 0,
  search: 1,
  library: 2,
  liked: 3,
  playlist: 4,
  album: 4,
  artist: 5,
  lyrics: 5,
  player: 5,
};

export function resolveSceneForPage(
  selected: PixelSceneId,
  page?: string,
  theme: PixelSceneThemeId = "nocturno",
): BuiltInPixelScene {
  if (
    selected !== "auto" &&
    !selected.startsWith("custom:") &&
    !selected.startsWith("custom-screen:") &&
    !selected.startsWith("custom-slide:") &&
    selected in PIXEL_SCENE_ASSETS
  ) {
    return selected as BuiltInPixelScene;
  }
  const builtInTheme = theme === "custom" ? "nocturno" : theme;
  const pool = THEME_POOLS[builtInTheme] ?? THEME_POOLS.nocturno;
  const idx = PAGE_SLOTS[page ?? "home"] ?? 0;
  return pool[idx % pool.length];
}

interface LayerSnapshot {
  key: string;
  src: string;
  isCustom: boolean;
}

interface PixelArtBackdropProps {
  scene: PixelSceneId;
  theme?: PixelSceneThemeId;
  pageContext?: string;
  opacity?: number;
  customSrc?: string;
  className?: string;
  preview?: boolean;
}

export function PixelArtBackdrop({
  scene,
  theme = "nocturno",
  pageContext,
  opacity = 55,
  customSrc,
  className = "",
  preview = false,
}: PixelArtBackdropProps) {
  const customBackgrounds = useSpotMelStore((s) => s.customBackgrounds);
  const activeCustomGroupId = useSpotMelStore((s) => s.activeCustomGroupId);
  const customSlideIntervalSec = useSpotMelStore((s) => s.customSlideIntervalSec);

  const slideGroupId = scene.startsWith("custom-slide:")
    ? scene.slice("custom-slide:".length)
    : null;
  const slideGroupItems = slideGroupId
    ? customBackgrounds.filter((b) => b.groupId === slideGroupId)
    : [];
  const slideCount = slideGroupItems.length;

  const [slideIndex, setSlideIndex] = useState(0);

  useEffect(() => {
    setSlideIndex(0);
  }, [slideGroupId, slideCount]);

  useEffect(() => {
    if (preview || !slideGroupId || slideCount <= 1) return;
    const ms = Math.max(5, customSlideIntervalSec) * 1000;
    const timer = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      setSlideIndex((prev) => (prev + 1) % slideCount);
    }, ms);
    return () => window.clearInterval(timer);
  }, [preview, slideGroupId, slideCount, customSlideIntervalSec]);

  let resolvedCustomUrl = customSrc;
  let activeKey = "";

  if (!resolvedCustomUrl && scene.startsWith("custom:")) {
    const targetId = scene.slice("custom:".length);
    const match = customBackgrounds.find((b) => b.id === targetId);
    if (match) {
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && scene.startsWith("custom-screen:")) {
    const groupId = scene.slice("custom-screen:".length);
    const groupItems = customBackgrounds.filter((b) => b.groupId === groupId);
    if (groupItems.length > 0) {
      const idx = PAGE_SLOTS[pageContext ?? "home"] ?? 0;
      const match = groupItems[idx % groupItems.length];
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && slideGroupId && slideCount > 0) {
    const match = slideGroupItems[slideIndex % slideCount];
    if (match) {
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && scene === "auto" && theme === "custom") {
    const groupItems = customBackgrounds.filter((b) => b.groupId === activeCustomGroupId);
    const pool = groupItems.length > 0 ? groupItems : customBackgrounds;
    if (pool.length > 0) {
      const idx = PAGE_SLOTS[pageContext ?? "home"] ?? 0;
      const match = pool[idx % pool.length];
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  }

  const fallbackBuiltIn = resolveSceneForPage(scene, pageContext, theme);
  const isCustom = Boolean(resolvedCustomUrl);
  const src = resolvedCustomUrl ?? PIXEL_SCENE_ASSETS[fallbackBuiltIn];
  if (!activeKey) {
    activeKey = isCustom ? `custom-preview-${src}` : fallbackBuiltIn;
  }
  const activeScene = isCustom ? "custom" : fallbackBuiltIn;

  const currentLayerRef = useRef<LayerSnapshot | null>(null);
  const [outgoingLayer, setOutgoingLayer] = useState<LayerSnapshot | null>(null);

  useEffect(() => {
    if (preview) {
      currentLayerRef.current = { key: activeKey, src, isCustom };
      setOutgoingLayer(null);
      return;
    }
    const prev = currentLayerRef.current;
    if (prev && prev.key !== activeKey) {
      setOutgoingLayer(prev);
      currentLayerRef.current = { key: activeKey, src, isCustom };
      const clearTimer = window.setTimeout(() => {
        setOutgoingLayer(null);
      }, 1120);
      return () => window.clearTimeout(clearTimer);
    }
    currentLayerRef.current = { key: activeKey, src, isCustom };
  }, [activeKey, src, isCustom, preview]);

  const pct = Math.max(0, Math.min(100, opacity)) / 100;
  const imgOpacity = preview ? Math.max(0.45, pct) : pct;
  const maskTop = preview ? 0.14 : (0.75 * (1 - pct)).toFixed(3);
  const maskMid = preview ? 0.42 : (0.16 + 0.72 * (1 - pct)).toFixed(3);
  const maskBot = preview ? 0.72 : (0.38 + 0.62 * (1 - pct)).toFixed(3);

  const targetStyle = {
    opacity: imgOpacity,
    "--backdrop-target-opacity": String(imgOpacity),
  } as CSSProperties;

  return (
    <div
      className={`pixel-backdrop ${className}`}
      data-scene={activeScene}
      data-custom={isCustom ? "true" : undefined}
      data-preview={preview}
      aria-hidden="true"
    >
      {!preview && outgoingLayer && (
        <img
          key={`out:${outgoingLayer.key}`}
          src={outgoingLayer.src}
          alt=""
          className="pixel-backdrop-img pixel-backdrop-img-outgoing"
          data-custom={outgoingLayer.isCustom ? "true" : undefined}
          style={{ opacity: imgOpacity }}
        />
      )}
      <img
        key={activeKey}
        src={src}
        alt=""
        className={`pixel-backdrop-img ${!preview && isCustom ? "is-crossfading" : ""}`}
        data-custom={isCustom ? "true" : undefined}
        style={targetStyle}
      />
      {!preview && !isCustom && (activeScene === "rain" || activeScene === "club_alley") && (
        <div className="pixel-ambient-rain" />
      )}
      {!preview &&
        !isCustom &&
        (activeScene === "lake" ||
          activeScene === "mountains" ||
          activeScene === "lighthouse" ||
          activeScene === "beach_biolum" ||
          activeScene === "beach_pier" ||
          activeScene === "beach_boardwalk" ||
          activeScene === "folk_trajinera") && <div className="pixel-ambient-mist" />}
      <div
        className="pixel-backdrop-mask"
        style={{
          background: `linear-gradient(180deg, rgba(8, 9, 12, ${maskTop}) 0%, rgba(8, 9, 12, ${maskMid}) 46%, rgba(8, 9, 12, ${maskBot}) 82%, rgba(8, 9, 12, ${preview ? 0.85 : Math.min(0.96, Number(maskBot) + 0.18)}) 100%)`,
        }}
      />
    </div>
  );
}
