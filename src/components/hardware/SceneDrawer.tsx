import { useEffect, useState, type CSSProperties } from "react";
import { Check, Shuffle, X } from "lucide-react";
import { getSceneGroups } from "../../i18n";
import {
  useSpotMelStore,
  useT,
  type PixelSceneId,
  type PixelSceneThemeId,
} from "../../store/useSpotMelStore";
import { PixelArtBackdrop } from "./PixelArtBackdrop";
import { triggerHaptic } from "./HardwareButton";

export function SceneDrawer() {
  const { t, language } = useT();
  const sceneGroups = getSceneGroups(language);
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

  const group = sceneGroups.find((g) => g.id === activeTab) ?? sceneGroups[0];

  const pickScene = (id: PixelSceneId, label: string, themeId: PixelSceneThemeId) => {
    triggerHaptic(10);
    setSceneTheme(themeId);
    setPixelScene(id);
    showToast(t("scene.toast", { group: group.label, label }));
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
        aria-label={t("scene.drawerAria")}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="scene-drawer-head">
          <div>
            <span className="hw-engraved-label">{t("scene.eyebrow")}</span>
            <h3>{group.heading}</h3>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label={t("scene.closeAria")}
            onClick={() => setSceneDrawerOpen(false)}
          >
            <X size={18} />
          </button>
        </div>

        <div className="scene-theme-tabs" role="tablist" aria-label={t("scene.tabsAria")}>
          {sceneGroups.map((g) => (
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
          onClick={() => pickScene("auto", t("scene.variedTitle"), activeTab)}
        >
          <span className="scene-auto-icon">
            <Shuffle size={16} />
          </span>
          <div className="scene-auto-copy">
            <strong>{t("scene.variedTitle")}</strong>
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
            <span className="hw-engraved-label">{t("scene.opacityLabel")}</span>
            <strong className="tabular-num">{sceneOpacity}%</strong>
          </div>
          <div className="scene-opacity-slider-row">
            <span className="scene-opacity-end">{t("scene.opacityLow")}</span>
            <input
              type="range"
              className="spotmel-slider"
              min={0}
              max={100}
              step={1}
              value={sceneOpacity}
              aria-label={t("scene.opacityAria")}
              style={{ "--slider-progress": `${sceneOpacity}%` } as CSSProperties}
              onChange={(e) => setSceneOpacity(Number(e.target.value))}
            />
            <span className="scene-opacity-end">{t("scene.opacityHigh")}</span>
          </div>
        </div>
      </div>
    </div>
  );
}
