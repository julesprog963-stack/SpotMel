import { Check, X } from "lucide-react";
import { getMp3SkinCopy } from "../../i18n";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { Mp3SkinId } from "../../types";
import { triggerHaptic } from "./HardwareButton";
import { SKIN_ARTWORK } from "./skinAssets";

export interface Mp3SkinMeta {
  id: Mp3SkinId;
  title: string;
  subtitle: string;
  tag: string;
  shellBg: string;
  screenBg: string;
  accent: string;
  wheelBg: string;
}

export const MP3_SKINS: Mp3SkinMeta[] = [
  {
    id: "walkman",
    title: "Walkman Obsidiana",
    subtitle: "Aluminio negro mate y OLED frío",
    tag: "CLÁSICO",
    shellBg: "linear-gradient(165deg, #1b1e26, #0f1116)",
    screenBg: "#0a0b0e",
    accent: "#7fb3e6",
    wheelBg: "#14171f",
  },
  {
    id: "atomic",
    title: "Atomic Purple",
    subtitle: "Carcasa morada traslúcida con circuito PCB",
    tag: "RETRO 98",
    shellBg: "linear-gradient(165deg, #4b2a73, #231238)",
    screenBg: "#12101a",
    accent: "#c084fc",
    wheelBg: "#1e1b26",
  },
  {
    id: "gameboy",
    title: "Pocket DMG",
    subtitle: "Consola retro con pantalla LCD oliva",
    tag: "8-BIT",
    shellBg: "linear-gradient(165deg, #cfd1c8, #a9aba1)",
    screenBg: "#8bac0f",
    accent: "#306230",
    wheelBg: "#26282c",
  },
  {
    id: "classic",
    title: "Classic Silver",
    subtitle: "Aluminio cepillado y rueda táctil blanca",
    tag: "2006",
    shellBg: "linear-gradient(165deg, #d7dde5, #9fa8b4)",
    screenBg: "#10141c",
    accent: "#60a5fa",
    wheelBg: "#f1f5f9",
  },
  {
    id: "cyber",
    title: "Cyber Glass",
    subtitle: "Cristal ahumado con borde cian y neón",
    tag: "FUTURO",
    shellBg: "linear-gradient(165deg, #0d1626, #070b14)",
    screenBg: "#060b16",
    accent: "#22d3ee",
    wheelBg: "#0f1c30",
  },
  {
    id: "cassette",
    title: "Tape Deck 84",
    subtitle: "Casete analógico con carretes giratorios",
    tag: "ANALOG",
    shellBg: "linear-gradient(165deg, #27221d, #161310)",
    screenBg: "#120f0c",
    accent: "#f59e0b",
    wheelBg: "#221d18",
  },
  {
    id: "minimal",
    title: "Studio Modern",
    subtitle: "Aluminio perla CNC y portada protagonista",
    tag: "MODERNO",
    shellBg: "linear-gradient(165deg, #e7eaef, #c8cdd6)",
    screenBg: "#0a0c10",
    accent: "#f8fafc",
    wheelBg: "#1a1d24",
  },
  {
    id: "titanium",
    title: "Titanium Hi-Fi",
    subtitle: "Titanio champán cepillado y dial dorado",
    tag: "AUDIÓFILO",
    shellBg: "linear-gradient(165deg, #c2b8a8, #7e7567)",
    screenBg: "#0c0d10",
    accent: "#e8b84b",
    wheelBg: "#1e2026",
  },
];

export function SkinDrawer() {
  const { t, language } = useT();
  const skinCopy = getMp3SkinCopy(language);
  const {
    skinDrawerOpen,
    setSkinDrawerOpen,
    mp3Skin,
    setMp3Skin,
    playerMode,
    setPlayerMode,
    showToast,
  } = useSpotMelStore();

  if (!skinDrawerOpen) return null;

  const pickSkin = (skin: Mp3SkinMeta) => {
    triggerHaptic(10);
    setPlayerMode("mp3");
    setMp3Skin(skin.id);
    const localized = skinCopy[skin.id];
    showToast(t("skin.selectedToast", { title: localized?.title ?? skin.title }));
  };

  return (
    <div
      className="scene-drawer-backdrop"
      role="presentation"
      onClick={() => setSkinDrawerOpen(false)}
    >
      <div
        className="scene-drawer skin-drawer"
        role="dialog"
        aria-label={t("skin.drawerAria")}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="scene-drawer-head">
          <div>
            <span className="hw-engraved-label">{t("skin.eyebrow")}</span>
            <h3>{t("skin.heading")}</h3>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label={t("skin.closeAria")}
            onClick={() => setSkinDrawerOpen(false)}
          >
            <X size={18} />
          </button>
        </div>

        <div className="player-mode-switch" role="tablist" aria-label={t("skin.modeAria")}>
          <button
            type="button"
            role="tab"
            aria-selected={playerMode === "mp3"}
            className="player-mode-btn"
            onClick={() => {
              triggerHaptic(8);
              setPlayerMode("mp3");
              showToast(t("sp.mp3ActiveToast"));
            }}
          >
            <strong>{t("skin.modeMp3Title")}</strong>
            <span>{t("skin.modeMp3Desc")}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={playerMode === "spotify"}
            className="player-mode-btn"
            onClick={() => {
              triggerHaptic(8);
              setPlayerMode("spotify");
              setSkinDrawerOpen(false);
              showToast(t("sp.modernActiveToast"));
            }}
          >
            <strong>{t("skin.modeModernTitle")}</strong>
            <span>{t("skin.modeModernDesc")}</span>
          </button>
        </div>

        <div className="skin-grid">
          {MP3_SKINS.map((skin) => {
            const active = mp3Skin === skin.id;
            const localized = skinCopy[skin.id];
            const title = localized?.title ?? skin.title;
            const subtitle = localized?.subtitle ?? skin.subtitle;
            const tag = localized?.tag ?? skin.tag;
            return (
              <button
                key={skin.id}
                type="button"
                className="skin-card"
                data-active={active}
                onClick={() => pickSkin(skin)}
              >
                <div className="skin-mini-preview" style={{ background: skin.shellBg }}>
                  <span className="skin-mini-tag">{tag}</span>
                  <img
                    src={SKIN_ARTWORK[skin.id]}
                    alt={title}
                    className="skin-mini-art"
                    loading="lazy"
                  />
                  {active && (
                    <span className="scene-card-check" aria-hidden="true">
                      <Check size={12} />
                    </span>
                  )}
                </div>
                <strong>{title}</strong>
                <span>{subtitle}</span>
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
