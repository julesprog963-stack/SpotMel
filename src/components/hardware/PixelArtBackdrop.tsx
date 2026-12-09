import lakeImg from "../../assets/scenes/lake.jpg";
import rainImg from "../../assets/scenes/rain.jpg";
import mountainsImg from "../../assets/scenes/mountains.jpg";
import stationImg from "../../assets/scenes/station.jpg";
import lighthouseImg from "../../assets/scenes/lighthouse.jpg";
import rooftopImg from "../../assets/scenes/rooftop.jpg";

import clubLaserImg from "../../assets/scenes/club_laser.webp";
import clubDjImg from "../../assets/scenes/club_dj.webp";
import clubBarImg from "../../assets/scenes/club_bar.webp";

import beachSunsetImg from "../../assets/scenes/beach_sunset.webp";
import beachBonfireImg from "../../assets/scenes/beach_bonfire.webp";
import beachPierImg from "../../assets/scenes/beach_pier.webp";
import beachPalapaImg from "../../assets/scenes/beach_palapa.webp";
import beachBiolumImg from "../../assets/scenes/beach_biolum.webp";

import folkPlazaImg from "../../assets/scenes/folk_plaza.webp";
import folkAltarImg from "../../assets/scenes/folk_altar.webp";
import folkCallejonImg from "../../assets/scenes/folk_callejon.webp";
import folkTrajineraImg from "../../assets/scenes/folk_trajinera.webp";
import folkHaciendaImg from "../../assets/scenes/folk_hacienda.webp";
import folkFeriaImg from "../../assets/scenes/folk_feria.webp";

import type {
  PixelSceneId,
  PixelSceneThemeId,
  SceneIntensity,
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
  beach_sunset: beachSunsetImg,
  beach_bonfire: beachBonfireImg,
  beach_pier: beachPierImg,
  beach_palapa: beachPalapaImg,
  beach_biolum: beachBiolumImg,
  folk_plaza: folkPlazaImg,
  folk_altar: folkAltarImg,
  folk_callejon: folkCallejonImg,
  folk_trajinera: folkTrajineraImg,
  folk_hacienda: folkHaciendaImg,
  folk_feria: folkFeriaImg,
};

const THEME_POOLS: Record<PixelSceneThemeId, ConcretePixelScene[]> = {
  nocturno: ["lake", "rain", "station", "lighthouse", "mountains", "rooftop"],
  antros: ["club_laser", "club_dj", "club_bar"],
  playero: ["beach_sunset", "beach_biolum", "beach_pier", "beach_bonfire", "beach_palapa"],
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
  intensity?: SceneIntensity;
  className?: string;
  preview?: boolean;
}

export function PixelArtBackdrop({
  scene,
  theme = "nocturno",
  pageContext,
  intensity = "medium",
  className = "",
  preview = false,
}: PixelArtBackdropProps) {
  const activeScene = resolveSceneForPage(scene, pageContext, theme);
  const src = PIXEL_SCENE_ASSETS[activeScene];

  return (
    <div
      className={`pixel-backdrop ${className}`}
      data-intensity={intensity}
      data-scene={activeScene}
      data-preview={preview}
      aria-hidden="true"
    >
      <img key={activeScene} src={src} alt="" className="pixel-backdrop-img" />
      {!preview && activeScene === "rain" && <div className="pixel-ambient-rain" />}
      {!preview &&
        (activeScene === "lake" ||
          activeScene === "mountains" ||
          activeScene === "lighthouse" ||
          activeScene === "beach_biolum" ||
          activeScene === "beach_pier" ||
          activeScene === "folk_trajinera") && <div className="pixel-ambient-mist" />}
      <div className="pixel-backdrop-mask" />
    </div>
  );
}
