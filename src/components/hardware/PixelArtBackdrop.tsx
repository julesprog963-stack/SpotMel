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

import type {
  PixelSceneId,
  PixelSceneThemeId,
} from "../../store/useSpotMelStore";

export type ConcretePixelScene = Exclude<PixelSceneId, "auto">;

export const PIXEL_SCENE_ASSETS: Record<ConcretePixelScene, string> = {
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

const THEME_POOLS: Record<PixelSceneThemeId, ConcretePixelScene[]> = {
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
): ConcretePixelScene {
  if (selected !== "auto" && selected in PIXEL_SCENE_ASSETS) {
    return selected;
  }
  const pool = THEME_POOLS[theme] ?? THEME_POOLS.nocturno;
  const idx = PAGE_SLOTS[page ?? "home"] ?? 0;
  return pool[idx % pool.length];
}

interface PixelArtBackdropProps {
  scene: PixelSceneId;
  theme?: PixelSceneThemeId;
  pageContext?: string;
  opacity?: number;
  className?: string;
  preview?: boolean;
}

export function PixelArtBackdrop({
  scene,
  theme = "nocturno",
  pageContext,
  opacity = 55,
  className = "",
  preview = false,
}: PixelArtBackdropProps) {
  const activeScene = resolveSceneForPage(scene, pageContext, theme);
  const src = PIXEL_SCENE_ASSETS[activeScene];
  const pct = Math.max(0, Math.min(100, opacity)) / 100;
  // Scale image visibility from invisible (0%) to crystal-clear bright (100%)
  const imgOpacity = preview ? Math.max(0.45, pct) : pct;
  const maskTop = preview ? 0.14 : (0.75 * (1 - pct)).toFixed(3);
  const maskMid = preview ? 0.42 : (0.16 + 0.72 * (1 - pct)).toFixed(3);
  const maskBot = preview ? 0.72 : (0.38 + 0.62 * (1 - pct)).toFixed(3);

  return (
    <div
      className={`pixel-backdrop ${className}`}
      data-scene={activeScene}
      data-preview={preview}
      aria-hidden="true"
    >
      <img
        key={activeScene}
        src={src}
        alt=""
        className="pixel-backdrop-img"
        style={{ opacity: imgOpacity }}
      />
      {!preview && (activeScene === "rain" || activeScene === "club_alley") && (
        <div className="pixel-ambient-rain" />
      )}
      {!preview &&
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
