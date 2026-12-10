import { useState, type CSSProperties } from "react";
import {
  CheckCircle2,
  ChevronLeft,
  Cpu,
  Disc3,
  Layers,
  LogIn,
  LogOut,
  Palette,
  RefreshCw,
  Sliders,
  Volume2,
} from "lucide-react";
import { api, EQ_PRESETS } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type { AppSettings, ShuffleMode, ThemeStyle } from "../types";
import { MP3_SKINS } from "./hardware/SkinDrawer";
import { SKIN_ARTWORK } from "./hardware/skinAssets";

const THEME_PALETTES: { id: ThemeStyle; title: string; subtitle: string }[] = [
  { id: "blue", title: "Azul hielo", subtitle: "Obsidiana · acento azul frío" },
  { id: "pink", title: "Rosa neón", subtitle: "Obsidiana · acento rosa suave" },
  { id: "emerald", title: "Esmeralda", subtitle: "Obsidiana · acento verde menta" },
  { id: "amber", title: "Ámbar cálido", subtitle: "Obsidiana · acento dorado retro" },
  { id: "violet", title: "Violeta", subtitle: "Obsidiana · acento lavanda" },
  { id: "silver", title: "Plata mono", subtitle: "Obsidiana · acento titanio claro" },
  { id: "crimson", title: "Carmesí", subtitle: "Obsidiana · acento rojo rubí" },
  { id: "cyan", title: "Cian eléctrico", subtitle: "Obsidiana · acento neón cian" },
  { id: "coral", title: "Coral fuego", subtitle: "Obsidiana · acento naranja coral" },
  { id: "lime", title: "Lima ácida", subtitle: "Obsidiana · acento verde lima" },
  { id: "indigo", title: "Índigo", subtitle: "Obsidiana · acento azul índigo" },
  { id: "rosegold", title: "Oro rosa", subtitle: "Obsidiana · acento champán rosa" },
];

const EQ_FREQS = ["31Hz", "62Hz", "125Hz", "250Hz", "500Hz", "1kHz", "2kHz", "4kHz", "8kHz", "16kHz"];

export function SettingsView() {
  const {
    settings,
    diagnostics,
    refreshHome,
    refreshLibrary,
    goBack,
    themeStyle,
    setThemeStyle,
    playerMode,
    setPlayerMode,
    mp3Skin,
    setMp3Skin,
    updateInfo,
    checkingUpdate,
    checkForUpdates,
    showToast,
  } = useSpotMelStore();
  const [manualCookie, setManualCookie] = useState("");
  const [loginBusy, setLoginBusy] = useState(false);
  const [updatingYtDlp, setUpdatingYtDlp] = useState(false);

  if (!settings) return null;

  const patchSetting = async (patch: Partial<AppSettings>, toastMsg?: string) => {
    try {
      const updated = await api.updateSettings(patch);
      useSpotMelStore.setState({ settings: updated });
      if (toastMsg) showToast(toastMsg);
    } catch (e) {
      showToast(`Error guardando ajuste: ${String(e)}`);
    }
  };

  const handleSelectTheme = async (style: ThemeStyle) => {
    await setThemeStyle(style);
    const meta = THEME_PALETTES.find((p) => p.id === style);
    showToast(`Paleta ${meta?.title ?? style} aplicada`);
  };

  const handleSpotifyLogin = async () => {
    setLoginBusy(true);
    try {
      const profile = await api.startSpotifyLogin();
      if (profile) {
        const updated = await api.getSettings();
        useSpotMelStore.setState({ settings: updated });
        showToast(`Spotify conectado: ${profile.displayName}`);
        await Promise.all([refreshHome(), refreshLibrary()]);
      } else {
        showToast("Inicia sesión con tu cuenta de Spotify para continuar");
      }
    } catch (e) {
      showToast(String(e));
    } finally {
      setLoginBusy(false);
    }
  };

  const handleManualCookie = async () => {
    const raw = manualCookie.trim();
    if (!raw) return;
    setLoginBusy(true);
    try {
      const profile = await api.completeSpotifyCookie(raw);
      setManualCookie("");
      const updated = await api.getSettings();
      useSpotMelStore.setState({ settings: updated });
      showToast(`Spotify conectado: ${profile.displayName}`);
      await Promise.all([refreshHome(), refreshLibrary()]);
    } catch (e) {
      showToast(String(e));
    } finally {
      setLoginBusy(false);
    }
  };

  const handleLogout = async () => {
    await api.logoutSpotify();
    const updated = await api.getSettings();
    useSpotMelStore.setState({ settings: updated });
    showToast("Sesión de Spotify cerrada");
  };

  return (
    <div className="view-stack settings-page">
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>Ajustes</h1>
      </div>

      <div className="view-header-row hide-mobile">
        <h1>Ajustes de SpotMel</h1>
      </div>

      {/* Spotify Account — Spotube-style 1-tap login */}
      <section className="settings-group spotify-hero-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge accent">
            <Disc3 size={18} />
          </span>
          <div>
            <h2>Cuenta de Spotify y Catálogo</h2>
            <p>
              Inicia sesión directamente con tu cuenta de Spotify para traer tus playlists y «Tus Me
              Gusta». El audio se reproduce gratis vía YouTube Music.
            </p>
          </div>
        </div>

        <div className="spotify-account-card">
          {settings.spotifyLoggedIn ? (
            <div className="spotify-connected-row">
              <div className="spotify-connected-info">
                <span className="connected-badge">
                  <CheckCircle2 size={16} /> Conectado como{" "}
                  <strong>{settings.spotifyUserName ?? "Usuario Spotify"}</strong>
                </span>
                <span className="muted-text">
                  Sesión activa · Renovación automática sin Client ID
                </span>
              </div>
              <button type="button" className="danger-btn" onClick={() => void handleLogout()}>
                <LogOut size={15} /> Cerrar sesión
              </button>
            </div>
          ) : (
            <div className="spotify-login-cta">
              <button
                type="button"
                className="primary-btn spotify-login-btn"
                disabled={loginBusy}
                onClick={() => void handleSpotifyLogin()}
              >
                <LogIn size={17} />
                {loginBusy ? "Abriendo Spotify..." : "Iniciar sesión con Spotify"}
              </button>
              <span className="muted-text">
                Solo inicia sesión en tu cuenta y listo — sin configuraciones ni claves API.
              </span>
            </div>
          )}

          {!settings.spotifyLoggedIn && (
            <details className="advanced-cookie-disclosure">
              <summary>Opción avanzada (pegar cookie sp_dc manualmente)</summary>
              <div className="field-inline">
                <input
                  type="password"
                  value={manualCookie}
                  onChange={(e) => setManualCookie(e.target.value)}
                  placeholder="sp_dc=..."
                />
                <button
                  type="button"
                  className="secondary-btn"
                  disabled={loginBusy || !manualCookie.trim()}
                  onClick={() => void handleManualCookie()}
                >
                  Conectar
                </button>
              </div>
            </details>
          )}
        </div>

        <div className="provider-toggle-cards">
          <button
            type="button"
            className="provider-option-card"
            data-selected={settings.metadataProvider === "spotify"}
            onClick={() => {
              if (!settings.spotifyLoggedIn) {
                void handleSpotifyLogin();
                return;
              }
              void useSpotMelStore.getState().switchProvider("spotify");
            }}
          >
            <strong>Spotify</strong>
            <span>Tus playlists, historial y «Tus Me Gusta» sincronizados.</span>
          </button>

          <button
            type="button"
            className="provider-option-card"
            data-selected={settings.metadataProvider === "ytmusic"}
            onClick={() => void useSpotMelStore.getState().switchProvider("ytmusic")}
          >
            <strong>YouTube Music</strong>
            <span>Catálogo abierto inmediato sin necesidad de cuenta.</span>
          </button>
        </div>
      </section>

      {/* 6 Color Palettes */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Palette size={18} />
          </span>
          <div>
            <h2>Estilo visual</h2>
            <p>Personaliza el color de acento en toda la aplicación.</p>
          </div>
        </div>

        <div className="theme-choice-grid">
          {THEME_PALETTES.map((p) => (
            <button
              key={p.id}
              type="button"
              className="theme-choice-card"
              data-selected={themeStyle === p.id}
              onClick={() => void handleSelectTheme(p.id)}
            >
              <span className={`theme-swatch ${p.id}`} aria-hidden="true" />
              <div>
                <strong>{p.title}</strong>
                <span>{p.subtitle}</span>
              </div>
            </button>
          ))}
        </div>
      </section>

      {/* 8 Customizable MP3 Player Skins */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Layers size={18} />
          </span>
          <div>
            <h2>Estilo del reproductor</h2>
            <p>Elige entre reproductor Spotify clásico o cualquiera de los 8 MP3 realistas.</p>
          </div>
        </div>

        <div className="player-mode-switch" role="tablist" aria-label="Modo de reproductor">
          <button
            type="button"
            role="tab"
            aria-selected={playerMode === "mp3"}
            className="player-mode-btn"
            onClick={() => {
              setPlayerMode("mp3");
              showToast("Modo MP3 Retro activado");
            }}
          >
            <strong>MP3 Retro</strong>
            <span>8 carcasas con rueda táctil</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={playerMode === "spotify"}
            className="player-mode-btn"
            onClick={() => {
              setPlayerMode("spotify");
              showToast("Modo Spotify normal activado");
            }}
          >
            <strong>Spotify Normal</strong>
            <span>Reproductor clásico limpio</span>
          </button>
        </div>

        <div className="skin-grid">
          {MP3_SKINS.map((skin) => (
            <button
              key={skin.id}
              type="button"
              className="skin-card"
              data-active={playerMode === "mp3" && mp3Skin === skin.id}
              onClick={() => {
                setPlayerMode("mp3");
                setMp3Skin(skin.id);
                showToast(`Reproductor: ${skin.title}`);
              }}
            >
              <div className="skin-mini-preview" style={{ background: skin.shellBg }}>
                <span className="skin-mini-tag">{skin.tag}</span>
                <img
                  src={SKIN_ARTWORK[skin.id]}
                  alt={skin.title}
                  className="skin-mini-art"
                  loading="lazy"
                />
              </div>
              <strong>{skin.title}</strong>
              <span>{skin.subtitle}</span>
            </button>
          ))}
        </div>
      </section>

      {/* Playback & Offline */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Volume2 size={18} />
          </span>
          <div>
            <h2>Reproducción y Offline</h2>
            <p>Controla calidad de audio, aleatorio y descargas locales.</p>
          </div>
        </div>

        <div className="settings-grid">
          <label className="field">
            <span>Calidad de audio (YouTube)</span>
            <select
              value={settings.audioQuality}
              onChange={(e) => void patchSetting({ audioQuality: e.target.value }, "Calidad actualizada")}
            >
              <option value="best">Máxima (Opus ~160–256 kbps)</option>
              <option value="high">Alta (~128 kbps)</option>
              <option value="medium">Ahorro de datos (~64 kbps)</option>
            </select>
          </label>

          <label className="field">
            <span>Modo aleatorio predeterminado</span>
            <select
              value={settings.shufflePreference}
              onChange={(e) =>
                void patchSetting({ shufflePreference: e.target.value as ShuffleMode })
              }
            >
              <option value="classic">Clásico</option>
              <option value="fewer_repeats">Menos repeticiones</option>
              <option value="smart_shuffle">Aleatorio inteligente</option>
            </select>
          </label>
        </div>

        <div className="toggle-list">
          <label className="toggle-row">
            <div>
              <strong>Descargar al dar «Me gusta»</strong>
              <span>Guarda offline en segundo plano tus canciones favoritas.</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.autoDownloadLiked}
              onChange={(e) =>
                void patchSetting(
                  { autoDownloadLiked: e.target.checked },
                  e.target.checked
                    ? "Auto-descarga de Me gusta activada"
                    : "Auto-descarga desactivada",
                )
              }
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>Modo sin conexión (Offline)</strong>
              <span>Reproduce únicamente tus descargas sin usar datos.</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.offlineMode}
              onChange={(e) => void patchSetting({ offlineMode: e.target.checked })}
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>Autoplay</strong>
              <span>Continúa con música similar al terminar la cola.</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.autoplay}
              onChange={(e) => void patchSetting({ autoplay: e.target.checked })}
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>Reproducción sin pausas (Gapless)</strong>
              <span>Pre-carga la siguiente pista antes de terminar la actual.</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.gapless}
              onChange={(e) => void patchSetting({ gapless: e.target.checked })}
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>Normalizar volumen</strong>
              <span>Equilibra la intensidad entre distintas fuentes de audio.</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.normalizeVolume}
              onChange={(e) => void patchSetting({ normalizeVolume: e.target.checked })}
            />
          </label>

          {diagnostics?.platform !== "android" && (
            <label className="toggle-row">
              <div>
                <strong>Minimizar a la bandeja</strong>
                <span>Mantiene la música activa al cerrar la ventana principal.</span>
              </div>
              <input
                type="checkbox"
                className="spotmel-switch"
                checked={settings.minimizeToTray}
                onChange={(e) => void patchSetting({ minimizeToTray: e.target.checked })}
              />
            </label>
          )}
        </div>

        <div className="field crossfade-field">
          <div className="queue-section-header">
            <span>Transición suave entre canciones</span>
            <strong className="tabular-num">
              {settings.crossfadeSecs <= 0
                ? "Desactivado"
                : `${(Math.min(6, settings.crossfadeSecs) * 0.25).toFixed(2)}s`}
            </strong>
          </div>
          <input
            type="range"
            className="spotmel-slider"
            min={0}
            max={6}
            step={1}
            value={Math.min(6, settings.crossfadeSecs)}
            style={{ "--slider-progress": `${(Math.min(6, settings.crossfadeSecs) / 6) * 100}%` } as CSSProperties}
            onChange={(e) => void patchSetting({ crossfadeSecs: Number(e.target.value) })}
          />
        </div>
      </section>

      {/* Equalizer */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Sliders size={18} />
          </span>
          <div>
            <h2>Ecualizador de 10 bandas</h2>
            <p>Ajuste en tiempo real sobre el motor de audio.</p>
          </div>
        </div>

        <div className="chip-scroll-row">
          {Object.keys(EQ_PRESETS).map((presetName) => (
            <button
              key={presetName}
              type="button"
              className="chip"
              aria-selected={settings.eqPreset === presetName}
              onClick={() =>
                void patchSetting(
                  { eqPreset: presetName, eqBands: EQ_PRESETS[presetName] },
                  `Ecualizador: ${presetName}`,
                )
              }
            >
              {presetName}
            </button>
          ))}
        </div>

        <div className="eq-grid">
          {EQ_FREQS.map((freq, idx) => {
            const val = settings.eqBands[idx] ?? 0;
            const pct = ((val + 12) / 24) * 100;
            return (
              <div key={freq} className="eq-band">
                <span className="eq-val tabular-num">{val > 0 ? `+${val}` : val}dB</span>
                <input
                  type="range"
                  className="spotmel-slider"
                  min={-12}
                  max={12}
                  step={1}
                  value={val}
                  style={{ "--slider-progress": `${pct}%` } as CSSProperties}
                  aria-label={`Banda ${freq}`}
                  onChange={(e) => {
                    const next = [...settings.eqBands];
                    next[idx] = Number(e.target.value);
                    void patchSetting({ eqPreset: "Custom", eqBands: next });
                  }}
                />
                <span className="eq-freq">{freq}</span>
              </div>
            );
          })}
        </div>
      </section>

      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Cpu size={18} />
          </span>
          <div>
            <h2>Motor nativo</h2>
            <p>Plataforma: {diagnostics?.platform ?? "..."}</p>
          </div>
        </div>

        <div className="diag-grid">
          <div>
            <span className="muted-label">Extractor</span>
            <strong>{diagnostics?.ytDlpVersion ?? "NewPipeExtractor nativo"}</strong>
          </div>
          <div>
            <span className="muted-label">Motor audio</span>
            <strong>
              {diagnostics?.platform === "android"
                ? "ExoPlayer Media3 nativo"
                : diagnostics?.mpvAvailable
                  ? "mpv disponible"
                  : "mpv faltante"}
            </strong>
          </div>
          <div>
            <span className="muted-label">Caché</span>
            <code>{diagnostics?.cacheDir ?? ""}</code>
          </div>
          <div>
            <span className="muted-label">Versión</span>
            <strong>v{updateInfo?.currentVersion ?? "1.0.5"}</strong>
          </div>
        </div>

        <div className="auth-actions">
          <button
            type="button"
            className="secondary-btn"
            disabled={checkingUpdate}
            onClick={() => void checkForUpdates(true)}
          >
            <RefreshCw size={15} className={checkingUpdate ? "spin" : ""} />
            {checkingUpdate
              ? "Buscando actualizaciones..."
              : updateInfo?.hasUpdate
                ? `Actualización disponible (v${updateInfo.latestVersion})`
                : "Buscar actualizaciones"}
          </button>

          {diagnostics?.platform !== "android" && (
            <button
              type="button"
              className="secondary-btn"
              disabled={updatingYtDlp}
              onClick={async () => {
                setUpdatingYtDlp(true);
                try {
                  const msg = await api.updateYtDlp();
                  showToast(msg || "yt-dlp actualizado");
                } catch (e) {
                  showToast(String(e));
                } finally {
                  setUpdatingYtDlp(false);
                }
              }}
            >
              <RefreshCw size={15} className={updatingYtDlp ? "spin" : ""} />
              {updatingYtDlp ? "Actualizando yt-dlp..." : "Actualizar yt-dlp"}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
