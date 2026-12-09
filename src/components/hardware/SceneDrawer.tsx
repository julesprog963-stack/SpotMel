import { useEffect, useState, type CSSProperties } from "react";
import { Check, Shuffle, X } from "lucide-react";
import {
  useSpotMelStore,
  type PixelSceneId,
  type PixelSceneThemeId,
} from "../../store/useSpotMelStore";
import { PixelArtBackdrop, type ConcretePixelScene } from "./PixelArtBackdrop";
import { triggerHaptic } from "./HardwareButton";

interface SceneItem {
  id: ConcretePixelScene;
  title: string;
  subtitle: string;
}

const SCENE_GROUPS: {
  id: PixelSceneThemeId;
  label: string;
  heading: string;
  autoHint: string;
  scenes: SceneItem[];
}[] = [
  {
    id: "nocturno",
    label: "Noche lluviosa",
    heading: "Paisaje nocturno",
    autoHint: "Alterna los 6 paisajes nocturnos entre Inicio, Buscar y Biblioteca",
    scenes: [
      { id: "lake", title: "Lago con niebla", subtitle: "Luna fría y pinos sobre agua oscura" },
      { id: "rain", title: "Calle lluviosa", subtitle: "Farola fría sobre asfalto mojado" },
      { id: "mountains", title: "Cordillera nevada", subtitle: "Cumbres obsidiana y cielo estrellado" },
      { id: "station", title: "Andén nocturno", subtitle: "Vías solitarias y señal azul pizarra" },
      { id: "lighthouse", title: "Faro costero", subtitle: "Haz plateado sobre oleaje nocturno" },
      { id: "rooftop", title: "Azotea nocturna", subtitle: "Horizonte urbano frío en calma" },
    ],
  },
  {
    id: "antros",
    label: "Fiestas / Antros",
    heading: "Fiestas y antros",
    autoHint: "Alterna los 6 escenarios nocturnos de antro y neón según la vista",
    scenes: [
      { id: "club_laser", title: "Pista láser", subtitle: "Rayos neón cian y magenta en pista oscura" },
      { id: "club_dj", title: "Cabina DJ", subtitle: "Tornamesas iluminadas y consola nocturna" },
      { id: "club_bar", title: "Lounge bar", subtitle: "Botellas retroiluminadas en barra de noche" },
      { id: "club_rooftop", title: "Terraza neón", subtitle: "Lounge en azotea con horizonte y serie cálida" },
      { id: "club_arcade", title: "Arcade nocturno", subtitle: "Cabinas CRT encendidas con reflejos neón" },
      { id: "club_alley", title: "Callejón neón", subtitle: "Asfalto mojado y letreros bajo la lluvia" },
    ],
  },
  {
    id: "playero",
    label: "Playero",
    heading: "Estilo playero",
    autoHint: "Alterna los 6 paisajes costeros nocturnos y de atardecer",
    scenes: [
      { id: "beach_sunset", title: "Atardecer costero", subtitle: "Palmeras oscuras y horizonte ámbar" },
      { id: "beach_bonfire", title: "Fogata en arena", subtitle: "Brasas cálidas frente a olas nocturnas" },
      { id: "beach_pier", title: "Muelle nocturno", subtitle: "Farol cálido sobre agua turquesa oscura" },
      { id: "beach_palapa", title: "Palapa cálida", subtitle: "Luces de serie bajo techo frente al mar" },
      { id: "beach_biolum", title: "Olas bioluminiscentes", subtitle: "Espuma azul neón bajo luna creciente" },
      { id: "beach_boardwalk", title: "Malecón nocturno", subtitle: "Pasarela costera con faroles y palmeras" },
    ],
  },
  {
    id: "folkloriko",
    label: "Folklórico",
    heading: "Estilo folklórico",
    autoHint: "Alterna los 6 escenarios tradicionales nocturnos entre vistas",
    scenes: [
      { id: "folk_plaza", title: "Plaza y kiosco", subtitle: "Papel picado y faroles cálidos de pueblo" },
      { id: "folk_altar", title: "Cempasúchil", subtitle: "Pétalos dorados y veladoras en la noche" },
      { id: "folk_callejon", title: "Callejón colonial", subtitle: "Piedra mojada, farol y bugambilias" },
      { id: "folk_trajinera", title: "Canal lunar", subtitle: "Trajinera nocturna con farol sobre el agua" },
      { id: "folk_hacienda", title: "Patio de hacienda", subtitle: "Arcos de cantera y fogón bajo estrellas" },
      { id: "folk_feria", title: "Feria de pueblo", subtitle: "Rueda iluminada y banderines de noche" },
    ],
  },
];

export function SceneDrawer() {
  const {
    sceneDrawerOpen,
    setSceneDrawerOpen,
    pixelScene,
    setPixelScene,
    sceneTheme,
    setSceneTheme,
    sceneOpacity,
    setSceneOpacity,
    showToast,
  } = useSpotMelStore();

  const [activeTab, setActiveTab] = useState<PixelSceneThemeId>(sceneTheme);

  useEffect(() => {
    if (sceneDrawerOpen) {
      setActiveTab(sceneTheme);
    }
  }, [sceneDrawerOpen, sceneTheme]);

  if (!sceneDrawerOpen) return null;

  const group = SCENE_GROUPS.find((g) => g.id === activeTab) ?? SCENE_GROUPS[0];

  const pickScene = (id: PixelSceneId, label: string, themeId: PixelSceneThemeId) => {
    triggerHaptic(10);
    setSceneTheme(themeId);
    setPixelScene(id);
    showToast(`Atmósfera (${group.label}): ${label}`);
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
            <span className="hw-engraved-label">ATMÓSFERA PIXEL ART</span>
            <h3>{group.heading}</h3>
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

        <div className="scene-theme-tabs" role="tablist" aria-label="Estilos de atmósfera">
          {SCENE_GROUPS.map((g) => (
            <button
              key={g.id}
              type="button"
              role="tab"
              aria-selected={activeTab === g.id}
              className="scene-theme-tab"
              onClick={() => {
                triggerHaptic(6);
                setActiveTab(g.id);
                if (pixelScene === "auto") {
                  setSceneTheme(g.id);
                }
              }}
            >
              {g.label}
            </button>
          ))}
        </div>

        <button
          type="button"
          className="scene-auto-row"
          data-active={pixelScene === "auto" && sceneTheme === activeTab}
          onClick={() => pickScene("auto", "Variado por pantalla", activeTab)}
        >
          <span className="scene-auto-icon">
            <Shuffle size={16} />
          </span>
          <div className="scene-auto-copy">
            <strong>Variado por pantalla</strong>
            <span>{group.autoHint}</span>
          </div>
          {pixelScene === "auto" && sceneTheme === activeTab && (
            <span className="scene-card-check inline" aria-hidden="true">
              <Check size={13} />
            </span>
          )}
        </button>

        <div className="scene-grid">
          {group.scenes.map((sc) => {
            const active = pixelScene === sc.id;
            return (
              <button
                key={sc.id}
                type="button"
                className="scene-card"
                data-active={active}
                onClick={() => pickScene(sc.id, sc.title, activeTab)}
              >
                <div className="scene-card-preview">
                  <PixelArtBackdrop
                    scene={sc.id}
                    theme={activeTab}
                    opacity={sceneOpacity}
                    preview
                  />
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

        <div className="scene-intensity-bar scene-opacity-control">
          <div className="scene-opacity-head">
            <span className="hw-engraved-label">VISIBILIDAD DEL FONDO</span>
            <strong className="tabular-num">{sceneOpacity}%</strong>
          </div>
          <div className="scene-opacity-slider-row">
            <span className="scene-opacity-end">Poco</span>
            <input
              type="range"
              className="spotmel-slider"
              min={0}
              max={100}
              step={1}
              value={sceneOpacity}
              aria-label="Visibilidad del fondo de atmósfera"
              style={{ "--slider-progress": `${sceneOpacity}%` } as CSSProperties}
              onChange={(e) => setSceneOpacity(Number(e.target.value))}
            />
            <span className="scene-opacity-end">Mucho</span>
          </div>
        </div>
      </div>
    </div>
  );
}
