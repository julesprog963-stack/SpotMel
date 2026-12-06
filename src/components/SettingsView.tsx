import { useEffect, useState, type CSSProperties } from "react";
import {
  CheckCircle2,
  ChevronLeft,
  Copy,
  Cpu,
  KeyRound,
  LogOut,
  Palette,
  RefreshCw,
  Sliders,
  Volume2,
} from "lucide-react";
import { api, EQ_PRESETS } from "../api";
import { useSpotMelStore } from "../store/useSpotMelStore";
import type { AppSettings, ShuffleMode, ThemeStyle } from "../types";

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
    showToast,
  } = useSpotMelStore();
  const [clientIdDraft, setClientIdDraft] = useState(settings?.spotifyClientId ?? "");
  const [showClientSetup, setShowClientSetup] = useState(!(settings?.spotifyClientId ?? "").trim());
  const [manualCode, setManualCode] = useState("");
  const [loginBusy, setLoginBusy] = useState(false);
  const [updatingYtDlp, setUpdatingYtDlp] = useState(false);

  useEffect(() => {
    if (settings?.spotifyClientId) {
      setClientIdDraft(settings.spotifyClientId);
    }
  }, [settings?.spotifyClientId]);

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
    showToast(style === "blue" ? "Estilo Azul aplicado" : "Estilo Rosa aplicado");
  };

  const handleSaveClientId = async () => {
    const trimmed = clientIdDraft.trim();
    await patchSetting({ spotifyClientId: trimmed }, "Client ID OAuth guardado");
    if (trimmed) setShowClientSetup(false);
  };

  const handleSpotifyOAuth = async () => {
    const effectiveId = clientIdDraft.trim() || settings.spotifyClientId.trim();
    if (!effectiveId) {
      setShowClientSetup(true);
      showToast("Pega primero tu Spotify OAuth Client ID abajo");
      return;
    }
    setLoginBusy(true);
    try {
      if (clientIdDraft.trim() && clientIdDraft.trim() !== settings.spotifyClientId) {
        await patchSetting({ spotifyClientId: clientIdDraft.trim() });
      }
      const profile = await api.startSpotifyLogin();
      if (profile) {
        const updated = await api.getSettings();
        useSpotMelStore.setState({ settings: updated });
        showToast(`Conectado a Spotify OAuth como ${profile.displayName}`);
        await Promise.all([refreshHome(), refreshLibrary()]);
      } else {
        showToast("Autoriza en el navegador y regresarás automáticamente a SpotMel");
      }
    } catch (e) {
      showToast(String(e));
    } finally {
      setLoginBusy(false);
    }
  };

  const handleManualCallback = async () => {
    const raw = manualCode.trim();
    if (!raw) return;
    let code = raw;
    try {
      if (raw.includes("code=")) {
        const parsed = new URL(raw);
        code = parsed.searchParams.get("code") ?? raw;
      }
    } catch {
      // keep raw
    }
    try {
      const profile = await api.completeSpotifyCallback(code);
      setManualCode("");
      const updated = await api.getSettings();
      useSpotMelStore.setState({ settings: updated });
      showToast(`Sesión Spotify activa: ${profile.displayName}`);
      await Promise.all([refreshHome(), refreshLibrary()]);
    } catch (e) {
      showToast(String(e));
    }
  };

  return (
    <div className="view-stack settings-page">
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label="Volver" onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>Configuración y estilo</h1>
      </div>

      <div className="view-header-row hide-mobile">
        <h1>Ajustes de SpotMel</h1>
      </div>

      {/* Dual Visual Style Switcher: Blue & Pink */}
      <section className="settings-card">
        <div className="settings-card-head">
          <Palette size={18} />
          <div>
            <h2>Estilo visual (Azul / Rosa)</h2>
            <p>Intercambia al instante entre Azul eléctrico y Rosa vibrante.</p>
          </div>
        </div>

        <div className="theme-choice-grid">
          <button
            type="button"
            className="theme-choice-card blue-preview"
            data-selected={themeStyle === "blue"}
            onClick={() => void handleSelectTheme("blue")}
          >
            <span className="theme-swatch blue" aria-hidden="true" />
            <div>
              <strong>Estilo Azul</strong>
              <span>Azul eléctrico sobre negro profundo</span>
            </div>
          </button>

          <button
            type="button"
            className="theme-choice-card pink-preview"
            data-selected={themeStyle === "pink"}
            onClick={() => void handleSelectTheme("pink")}
          >
            <span className="theme-swatch pink" aria-hidden="true" />
            <div>
              <strong>Estilo Rosa</strong>
              <span>Rosa vibrante sobre noche oscura</span>
            </div>
          </button>
        </div>
      </section>

      {/* Spotify OAuth 2.0 + Metadata Dual */}
      <section className="settings-card">
        <div className="settings-card-head">
          <KeyRound size={18} />
          <div>
            <h2>Cuenta de Spotify (OAuth 2.0) y Catálogo</h2>
            <p>
              Inicia sesión mediante Spotify OAuth oficial para cargar tus playlists y «Tus Me
              Gusta», mientras YouTube Music reproduce el audio.
            </p>
          </div>
        </div>

        <div className="provider-toggle-cards">
          <button
            type="button"
            className="provider-option-card"
            data-selected={settings.metadataProvider === "ytmusic"}
            onClick={() => void useSpotMelStore.getState().switchProvider("ytmusic")}
          >
            <strong>YouTube Music</strong>
            <span>Catálogo inmediato sin cuenta externa.</span>
          </button>

          <button
            type="button"
            className="provider-option-card"
            data-selected={settings.metadataProvider === "spotify"}
            onClick={() => {
              if (!settings.spotifyLoggedIn) {
                void handleSpotifyOAuth();
                return;
              }
              void useSpotMelStore.getState().switchProvider("spotify");
            }}
          >
            <strong>Spotify OAuth</strong>
            <span>Tu cuenta Spotify con audio YouTube y descargas en Tus Me Gusta.</span>
          </button>
        </div>

        <div className="spotify-auth-box">
          <div className="auth-actions">
            {settings.spotifyLoggedIn ? (
              <>
                <span className="connected-badge">
                  <CheckCircle2 size={15} /> OAuth conectado:{" "}
                  <strong>{settings.spotifyUserName ?? "Usuario Spotify"}</strong>
                </span>
                <button
                  type="button"
                  className="danger-btn"
                  onClick={() =>
                    void api.logoutSpotify().then(async () => {
                      useSpotMelStore.setState({ settings: await api.getSettings() });
                      showToast("Sesión de Spotify cerrada");
                    })
                  }
                >
                  <LogOut size={15} /> Cerrar sesión
                </button>
              </>
            ) : (
              <button
                type="button"
                className="primary-btn"
                disabled={loginBusy}
                onClick={() => void handleSpotifyOAuth()}
              >
                {loginBusy ? "Abriendo Spotify OAuth..." : "Iniciar sesión con Spotify (OAuth)"}
              </button>
            )}

            <button
              type="button"
              className="secondary-btn"
              onClick={() => setShowClientSetup((v) => !v)}
            >
              {showClientSetup ? "Ocultar config OAuth" : "Configurar Client ID"}
            </button>
          </div>

          {showClientSetup && (
            <div className="oauth-setup-panel">
              <div className="field-inline">
                <label className="field" style={{ flex: 1 }}>
                  <span>Spotify OAuth Client ID (developer.spotify.com)</span>
                  <input
                    type="text"
                    value={clientIdDraft}
                    onChange={(e) => setClientIdDraft(e.target.value)}
                    placeholder="Pega tu Client ID OAuth"
                  />
                </label>
                <button
                  type="button"
                  className="secondary-btn"
                  onClick={() => void handleSaveClientId()}
                >
                  Guardar
                </button>
              </div>

              <div className="redirect-uri-row">
                <button
                  type="button"
                  className="chip"
                  onClick={() => {
                    void navigator.clipboard.writeText("spotmel://callback");
                    showToast("Copiado: spotmel://callback");
                  }}
                >
                  <Copy size={12} /> spotmel://callback
                </button>
                <button
                  type="button"
                  className="chip"
                  onClick={() => {
                    void navigator.clipboard.writeText("http://127.0.0.1:43891/callback");
                    showToast("Copiado: http://127.0.0.1:43891/callback");
                  }}
                >
                  <Copy size={12} /> http://127.0.0.1:43891/callback
                </button>
              </div>

              {!settings.spotifyLoggedIn && (
                <div className="field-inline">
                  <input
                    type="text"
                    value={manualCode}
                    onChange={(e) => setManualCode(e.target.value)}
                    placeholder="O pega aquí la URL callback si autorizaste en otro navegador..."
                  />
                  <button
                    type="button"
                    className="secondary-btn"
                    disabled={!manualCode.trim()}
                    onClick={() => void handleManualCallback()}
                  >
                    Completar
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      </section>

      {/* Playback & Offline */}
      <section className="settings-card">
        <div className="settings-card-head">
          <Volume2 size={18} />
          <div>
            <h2>Reproducción, Aleatorio y Offline</h2>
            <p>Las descargas se administran igual que Spotify desde «Tus Me Gusta» y tus playlists.</p>
          </div>
        </div>

        <div className="settings-grid">
          <label className="field">
            <span>Calidad de audio (YouTube Music)</span>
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
              <option value="fewer_repeats">Menos repeticiones (recencia real)</option>
              <option value="smart_shuffle">Aleatorio inteligente (con recomendaciones)</option>
            </select>
          </label>
        </div>

        <label className="toggle-row">
          <div>
            <strong>Descargar automáticamente al dar «Me gusta»</strong>
            <span>Guarda offline en segundo plano cada canción marcada en Tus Me Gusta.</span>
          </div>
          <input
            type="checkbox"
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
            <span>Usa solo canciones descargadas sin consumir datos.</span>
          </div>
          <input
            type="checkbox"
            checked={settings.offlineMode}
            onChange={(e) => void patchSetting({ offlineMode: e.target.checked })}
          />
        </label>

        <label className="toggle-row">
          <div>
            <strong>Autoplay</strong>
            <span>Continúa automáticamente con radio similar al terminar la cola.</span>
          </div>
          <input
            type="checkbox"
            checked={settings.autoplay}
            onChange={(e) => void patchSetting({ autoplay: e.target.checked })}
          />
        </label>

        <label className="toggle-row">
          <div>
            <strong>Reproducción sin pausas (Gapless)</strong>
            <span>Pre-carga la siguiente canción antes de terminar la actual.</span>
          </div>
          <input
            type="checkbox"
            checked={settings.gapless}
            onChange={(e) => void patchSetting({ gapless: e.target.checked })}
          />
        </label>

        <label className="toggle-row">
          <div>
            <strong>Normalizar volumen</strong>
            <span>Equilibra la intensidad entre distintas fuentes de YouTube.</span>
          </div>
          <input
            type="checkbox"
            checked={settings.normalizeVolume}
            onChange={(e) => void patchSetting({ normalizeVolume: e.target.checked })}
          />
        </label>

        <label className="toggle-row">
          <div>
            <strong>Minimizar a la bandeja (Linux Desktop)</strong>
            <span>Mantiene la música activa al cerrar la ventana principal.</span>
          </div>
          <input
            type="checkbox"
            checked={settings.minimizeToTray}
            onChange={(e) => void patchSetting({ minimizeToTray: e.target.checked })}
          />
        </label>

        <div className="field">
          <div className="queue-section-header">
            <span>Crossfade entre canciones</span>
            <strong>{settings.crossfadeSecs}s</strong>
          </div>
          <input
            type="range"
            className="spotmel-slider"
            min={0}
            max={12}
            step={1}
            value={settings.crossfadeSecs}
            style={{ "--slider-progress": `${(settings.crossfadeSecs / 12) * 100}%` } as CSSProperties}
            onChange={(e) => void patchSetting({ crossfadeSecs: Number(e.target.value) })}
          />
        </div>
      </section>

      {/* Equalizer */}
      <section className="settings-card">
        <div className="settings-card-head">
          <Sliders size={18} />
          <div>
            <h2>Ecualizador de 10 bandas</h2>
            <p>Aplicado en tiempo real al motor de audio.</p>
          </div>
        </div>

        <div className="chip-row">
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
                <span className="eq-val">{val > 0 ? `+${val}` : val}dB</span>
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

      <section className="settings-card">
        <div className="settings-card-head">
          <Cpu size={18} />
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
        </div>

        {diagnostics?.platform !== "android" && (
          <div className="auth-actions">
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
          </div>
        )}
      </section>
    </div>
  );
}
