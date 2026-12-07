import { Check, Shuffle, X } from "lucide-react";
import {
  useSpotMelStore,
  type PixelSceneId,
  type SceneIntensity,
} from "../../store/useSpotMelStore";
import { PixelArtBackdrop, type ConcretePixelScene } from "./PixelArtBackdrop";
import { triggerHaptic } from "./HardwareButton";

const SCENES: { id: ConcretePixelScene; title: string; subtitle: string }[] = [
  { id: "lake", title: "Lago con niebla", subtitle: "Luna fría y pinos sobre agua oscura" },
  { id: "rain", title: "Calle lluviosa", subtitle: "Farola fría sobre asfalto mojado" },
  { id: "mountains", title: "Cordillera nevada", subtitle: "Cumbres obsidiana y cielo estrellado" },
  { id: "station", title: "Andén nocturno", subtitle: "Vías solitarias y señal azul pizarra" },
  { id: "lighthouse", title: "Faro costero", subtitle: "Haz plateado sobre oleaje nocturno" },
  { id: "rooftop", title: "Azotea nocturna", subtitle: "Horizonte urbano frío en calma" },
];

const INTENSITIES: { id: SceneIntensity; label: string }[] = [
  { id: "low", label: "Sutil" },
  { id: "medium", label: "Normal" },
  { id: "high", label: "Intensa" },
];

export function SceneDrawer() {
  const {
    sceneDrawerOpen,
    setSceneDrawerOpen,
    pixelScene,
    setPixelScene,
    sceneIntensity,
    setSceneIntensity,
    showToast,
  } = useSpotMelStore();

  if (!sceneDrawerOpen) return null;

  const pickScene = (id: PixelSceneId, label: string) => {
    triggerHaptic(10);
    setPixelScene(id);
    showToast(`Atmósfera: ${label}`);
  };

  return (
    <div
      className="scene-drawer-backdrop"
      role="presentation"
      onClick={() => setSceneDrawerOpen(false)}
    >
      <div
        className="scene-drawer"
        role="dialog"
        aria-label="Selector de atmósfera"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="scene-drawer-head">
          <div>
            <span className="hw-engraved-label">ATMÓSFERA</span>
            <h3>Paisaje nocturno</h3>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label="Cerrar selector"
            onClick={() => setSceneDrawerOpen(false)}
          >
            <X size={18} />
          </button>
        </div>

        <button
          type="button"
          className="scene-auto-row"
          data-active={pixelScene === "auto"}
          onClick={() => pickScene("auto", "Variado por pantalla")}
        >
          <span className="scene-auto-icon">
            <Shuffle size={16} />
          </span>
          <div className="scene-auto-copy">
            <strong>Variado por pantalla</strong>
            <span>Alterna los 6 paisajes automáticamente entre Inicio, Buscar, Biblioteca y MP3</span>
          </div>
          {pixelScene === "auto" && (
            <span className="scene-card-check inline" aria-hidden="true">
              <Check size={13} />
            </span>
          )}
        </button>

        <div className="scene-grid">
          {SCENES.map((sc) => {
            const active = pixelScene === sc.id;
            return (
              <button
                key={sc.id}
                type="button"
                className="scene-card"
                data-active={active}
                onClick={() => pickScene(sc.id, sc.title)}
              >
                <div className="scene-card-preview">
                  <PixelArtBackdrop scene={sc.id} intensity={sceneIntensity} preview />
                  {active && (
                    <span className="scene-card-check" aria-hidden="true">
                      <Check size={13} />
                    </span>
                  )}
                </div>
                <strong>{sc.title}</strong>
                <span>{sc.subtitle}</span>
              </button>
            );
          })}
        </div>

        <div className="scene-intensity-bar">
          <span className="hw-engraved-label">LUMINANCIA</span>
          <div className="scene-intensity-pills">
            {INTENSITIES.map((it) => (
              <button
                key={it.id}
                type="button"
                className="chip"
                aria-selected={sceneIntensity === it.id}
                onClick={() => {
                  triggerHaptic(6);
                  setSceneIntensity(it.id);
                }}
              >
                {it.label}
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
