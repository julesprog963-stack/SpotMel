import lakeImg from "../../assets/scenes/lake.jpg";
import rainImg from "../../assets/scenes/rain.jpg";
import mountainsImg from "../../assets/scenes/mountains.jpg";
import stationImg from "../../assets/scenes/station.jpg";
import lighthouseImg from "../../assets/scenes/lighthouse.jpg";
import rooftopImg from "../../assets/scenes/rooftop.jpg";
import type { PixelSceneId, SceneIntensity } from "../../store/useSpotMelStore";

export type ConcretePixelScene = Exclude<PixelSceneId, "auto">;

export const PIXEL_SCENE_ASSETS: Record<ConcretePixelScene, string> = {
  lake: lakeImg,
  rain: rainImg,
  mountains: mountainsImg,
  station: stationImg,
  lighthouse: lighthouseImg,
  rooftop: rooftopImg,
};

export function resolveSceneForPage(
  selected: PixelSceneId,
  page?: string,
): ConcretePixelScene {
  if (selected !== "auto") return selected;
  switch (page) {
    case "home":
      return "lake";
    case "search":
      return "rain";
    case "library":
      return "station";
    case "liked":
      return "lighthouse";
    case "playlist":
    case "album":
      return "mountains";
    case "artist":
    case "lyrics":
    case "player":
      return "rooftop";
    default:
      return "lake";
  }
}

interface PixelArtBackdropProps {
  scene: PixelSceneId;
  pageContext?: string;
  intensity?: SceneIntensity;
  className?: string;
  preview?: boolean;
}

export function PixelArtBackdrop({
  scene,
  pageContext,
  intensity = "medium",
  className = "",
  preview = false,
}: PixelArtBackdropProps) {
  const activeScene = resolveSceneForPage(scene, pageContext);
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
      {!preview && (activeScene === "lake" || activeScene === "mountains" || activeScene === "lighthouse") && (
        <div className="pixel-ambient-mist" />
      )}
      <div className="pixel-backdrop-mask" />
    </div>
  );
}
