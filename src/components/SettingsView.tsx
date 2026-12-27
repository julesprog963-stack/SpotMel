import { useEffect, useState, type CSSProperties } from "react";
import { GoogleDriveSettingsSection } from "./GoogleDriveSettingsSection";
import {
  CheckCircle2,
  ChevronLeft,
  Cpu,
  Disc3,
  FolderPlus,
  Globe,
  HardDrive,
  Layers,
  Link2,
  LogIn,
  LogOut,
  Palette,
  RefreshCw,
  Sliders,
  Trash2,
  Volume2,
} from "lucide-react";
import { api, EQ_PRESETS } from "../api";
import { getMp3SkinCopy, getThemePalettes, translate } from "../i18n";
import { APP_VERSION, useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { AppSettings, ShuffleMode, ThemeStyle } from "../types";
import { formatLocalDirLabel } from "../utils/localFolders";
import { MP3_SKINS } from "./hardware/SkinDrawer";
import { SKIN_ARTWORK } from "./hardware/skinAssets";

const EQ_FREQS = ["31Hz", "62Hz", "125Hz", "250Hz", "500Hz", "1kHz", "2kHz", "4kHz", "8kHz", "16kHz"];

export function SettingsView() {
  const { t, language } = useT();
  const themePalettes = getThemePalettes(language);
  const skinCopy = getMp3SkinCopy(language);
  const {
    settings,
    diagnostics,
    localTracks,
    navigate,
    refreshHome,
    refreshLibrary,
    goBack,
    themeStyle,
    setThemeStyle,
    languagePref,
    setLanguagePref,
    playerMode,
    setPlayerMode,
    mp3Skin,
    setMp3Skin,
    updateInfo,
    checkingUpdate,
    checkForUpdates,
    openUpdateModal,
    showToast,
  } = useSpotMelStore();
  const [manualCookie, setManualCookie] = useState("");
  const [loginBusy, setLoginBusy] = useState(false);
  const [ytmManualCookie, setYtmManualCookie] = useState("");
  const [ytmLoginBusy, setYtmLoginBusy] = useState(false);
  const [updatingYtDlp, setUpdatingYtDlp] = useState(false);
  const [scanningLocal, setScanningLocal] = useState(false);
  const [linksEnabled, setLinksEnabled] = useState<boolean>(false);

  useEffect(() => {
    if (diagnostics?.platform !== "android") return;
    const checkLinks = () => {
      void api.areSpotifyLinksEnabled().then(setLinksEnabled).catch(() => {});
    };
    checkLinks();
    window.addEventListener("spotmel-resume", checkLinks);
    return () => window.removeEventListener("spotmel-resume", checkLinks);
  }, [diagnostics?.platform]);

  if (!settings) return null;

  const patchSetting = async (patch: Partial<AppSettings>, toastMsg?: string) => {
    try {
      const updated = await api.updateSettings(patch);
      useSpotMelStore.setState({ settings: updated });
      if (toastMsg) showToast(toastMsg);
    } catch (e) {
      showToast(t("set.saveError", { err: String(e) }));
    }
  };

  const handleSelectTheme = async (style: ThemeStyle) => {
    await setThemeStyle(style);
    const meta = themePalettes.find((p) => p.id === style);
    showToast(t("set.themeApplied", { name: meta?.title ?? style }));
  };

  const handleSpotifyLogin = async () => {
    setLoginBusy(true);
    try {
      const profile = await api.startSpotifyLogin();
      if (profile) {
        const updated = await api.getSettings();
        useSpotMelStore.setState({ settings: updated });
        showToast(t("app.spotifyConnected", { name: profile.displayName }));
        await Promise.all([refreshHome(), refreshLibrary()]);
      } else {
        showToast(t("set.loginPromptToast"));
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
      showToast(t("app.spotifyConnected", { name: profile.displayName }));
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
    await Promise.all([refreshHome(), refreshLibrary()]);
    showToast(t("set.loggedOutToast"));
  };

  const handleYtmLogin = async () => {
    setYtmLoginBusy(true);
    try {
      const profile = await api.startYtMusicLogin();
      if (profile) {
        const updated = await api.getSettings();
        useSpotMelStore.setState({ settings: updated });
        await refreshLibrary();
        showToast(t("set.ytmConnectedToast", { name: profile.displayName }));
      } else {
        showToast(t("set.ytmPromptToast"));
      }
    } catch (e) {
      showToast(String(e));
    } finally {
      setYtmLoginBusy(false);
    }
  };

  const handleYtmManualCookie = async () => {
    const raw = ytmManualCookie.trim();
    if (!raw) return;
    setYtmLoginBusy(true);
    try {
      const profile = await api.completeYtMusicCookie(raw);
      setYtmManualCookie("");
      const updated = await api.getSettings();
      useSpotMelStore.setState({ settings: updated });
      await refreshLibrary();
      showToast(t("set.ytmConnectedToast", { name: profile.displayName }));
    } catch (e) {
      showToast(String(e));
    } finally {
      setYtmLoginBusy(false);
    }
  };

  const handleYtmLogout = async () => {
    await api.logoutYtMusic();
    const updated = await api.getSettings();
    useSpotMelStore.setState({ settings: updated });
    await refreshLibrary();
    showToast(t("set.ytmLoggedOutToast"));
  };

  const runLocalScan = async () => {
    setScanningLocal(true);
    try {
      const tracks = await api.scanLocalFiles();
      useSpotMelStore.setState({ localTracks: tracks });
      showToast(t("local.scanDone", { count: tracks.length }));
    } catch (e) {
      showToast(String(e));
    } finally {
      setScanningLocal(false);
    }
  };

  const handleAddLocalFolder = async () => {
    try {
      if (diagnostics?.platform === "android") {
        await api.requestLocalAudioPermission().catch(() => false);
      }
      const picked = await api.pickLocalMusicDir();
      if (!picked) return;
      const currentDirs = settings.localMusicDirs ?? [];
      if (currentDirs.includes(picked)) {
        await runLocalScan();
        return;
      }
      const nextDirs = [...currentDirs, picked];
      const updated = await api.updateSettings({ localMusicDirs: nextDirs });
      useSpotMelStore.setState({ settings: updated });
      await runLocalScan();
    } catch (e) {
      showToast(String(e));
    }
  };

  const handleRemoveLocalFolder = async (dir: string) => {
    const nextDirs = (settings.localMusicDirs ?? []).filter((d) => d !== dir);
    await patchSetting({ localMusicDirs: nextDirs });
    await runLocalScan();
  };

  return (
    <div className="view-stack settings-page">
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>{t("set.titleMobile")}</h1>
      </div>

      <div className="view-header-row hide-mobile">
        <h1>{t("set.titleDesktop")}</h1>
      </div>

      {/* App Language */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Globe size={18} />
          </span>
          <div>
            <h2>{t("set.langTitle")}</h2>
            <p>{t("set.langDesc")}</p>
          </div>
        </div>

        <div className="chip-row" role="tablist" aria-label={t("set.langTitle")}>
          {(
            [
              ["auto", t("set.langAuto")],
              ["es", t("set.langEs")],
              ["en", t("set.langEn")],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={languagePref === id}
              className="chip"
              onClick={() => {
                setLanguagePref(id);
                const resolved = useSpotMelStore.getState().language;
                showToast(
                  translate(
                    resolved,
                    "set.langToast",
                    { label: id === "auto" ? translate(resolved, "set.langAuto") : label },
                  ),
                );
              }}
            >
              {label}
            </button>
          ))}
        </div>
      </section>

      {/* Spotify OAuth Login */}
      <section className="settings-group spotify-hero-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge accent">
            <Disc3 size={18} />
          </span>
          <div>
            <h2>{t("set.spotifyTitle")}</h2>
            <p>{t("set.spotifyDesc")}</p>
          </div>
        </div>

        <div className="spotify-account-card">
          {settings.spotifyLoggedIn ? (
            <div className="spotify-connected-row">
              <div className="spotify-connected-info">
                <span className="connected-badge">
                  <CheckCircle2 size={16} /> {t("set.connectedAs")}{" "}
                  <strong>{settings.spotifyUserName ?? t("set.spotifyUser")}</strong>
                </span>
                <span className="muted-text">{t("set.sessionActive")}</span>
              </div>
              <button type="button" className="danger-btn" onClick={() => void handleLogout()}>
                <LogOut size={15} /> {t("set.logout")}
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
                {loginBusy ? t("set.openingSpotify") : t("set.loginSpotify")}
              </button>
              <span className="muted-text">{t("set.loginHint")}</span>
            </div>
          )}

          <div className="profile-settings-shortcut">
            <div>
              <strong>{settings.localUserName || settings.spotifyUserName || "SpotMel"}</strong>
              <span className="muted-text">{settings.localUserBio || t("prof.settingsShortcutSub")}</span>
            </div>
            <button
              type="button"
              className="secondary-btn"
              onClick={() => useSpotMelStore.getState().navigate({ page: "profile" })}
            >
              {t("prof.openWall")}
            </button>
          </div>

          {!settings.spotifyLoggedIn && (
            <details className="advanced-cookie-disclosure">
              <summary>{t("set.advancedCookie")}</summary>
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
                  {t("set.connect")}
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
            <span>{t("set.spotifyCardDesc")}</span>
          </button>

          <button
            type="button"
            className="provider-option-card"
            data-selected={settings.metadataProvider === "ytmusic"}
            onClick={() => void useSpotMelStore.getState().switchProvider("ytmusic")}
          >
            <strong>YouTube Music</strong>
            <span>{t("set.ytmCardDesc")}</span>
          </button>
        </div>
      </section>

      {/* Independent YouTube Music Account (Coexistence) */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge accent">
            <Disc3 size={18} />
          </span>
          <div>
            <h2>{t("set.ytmAccountTitle")}</h2>
            <p>{t("set.ytmAccountDesc")}</p>
          </div>
        </div>

        <div className="spotify-account-card">
          {settings.ytmusicLoggedIn ? (
            <div className="spotify-connected-row">
              <div className="spotify-connected-info">
                <span className="connected-badge">
                  <CheckCircle2 size={16} /> {t("set.connectedAs")}{" "}
                  <strong>{settings.ytmusicUserName ?? "YouTube Music"}</strong>
                </span>
                <span className="muted-text">{t("set.ytmSessionActive")}</span>
              </div>
              <button type="button" className="danger-btn" onClick={() => void handleYtmLogout()}>
                <LogOut size={15} /> {t("set.logout")}
              </button>
            </div>
          ) : (
            <div className="spotify-login-cta">
              <button
                type="button"
                className="secondary-btn spotify-login-btn"
                disabled={ytmLoginBusy}
                onClick={() => void handleYtmLogin()}
              >
                <LogIn size={17} />
                {ytmLoginBusy ? t("set.ytmOpening") : t("set.ytmLoginBtn")}
              </button>
              <span className="muted-text">{t("set.ytmLoginHint")}</span>
            </div>
          )}

          <p className="muted-text" style={{ margin: "10px 0 0", fontSize: 12 }}>
            {t("set.ytmLikesDisclaimer")}
          </p>

          {!settings.ytmusicLoggedIn && (
            <details className="advanced-cookie-disclosure" style={{ marginTop: 10 }}>
              <summary>{t("set.ytmAdvancedCookie")}</summary>
              <div className="field-inline">
                <input
                  type="password"
                  value={ytmManualCookie}
                  onChange={(e) => setYtmManualCookie(e.target.value)}
                  placeholder="SAPISID=...; __Secure-3PAPISID=..."
                />
                <button
                  type="button"
                  className="secondary-btn"
                  disabled={ytmLoginBusy || !ytmManualCookie.trim()}
                  onClick={() => void handleYtmManualCookie()}
                >
                  {t("set.connect")}
                </button>
              </div>
            </details>
          )}
        </div>
      </section>

      {/* Open with SpotMel (Spotify & YouTube Music deep-link settings) */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Link2 size={18} />
          </span>
          <div style={{ flex: 1 }}>
            <h2>{t("set.linksTitle")}</h2>
            <p>{t("set.linksDesc")}</p>
          </div>
          {diagnostics?.platform === "android" && (
            <span className="settings-links-badge" data-active={linksEnabled}>
              {linksEnabled ? t("set.linksStatusActive") : t("set.linksStatusPending")}
            </span>
          )}
        </div>
        {diagnostics?.platform === "android" ? (
          <div className="settings-links-actions">
            <button
              type="button"
              className="secondary-btn settings-links-btn"
              onClick={() => void api.openAndroidLinkSettings()}
            >
              <Link2 size={15} /> {linksEnabled ? t("set.linksBtnActive") : t("set.linksBtn")}
            </button>
            <p className="muted-text" style={{ margin: 0 }}>
              {t("set.linksHint")}
            </p>
          </div>
        ) : (
          <p className="muted-text" style={{ margin: 0 }}>
            {t("set.linksDesktop")}
          </p>
        )}
      </section>

      <GoogleDriveSettingsSection />

      {/* Local Music (FLAC / MP3 / Opus) */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <HardDrive size={18} />
          </span>
          <div>
            <h2>{t("set.localTitle")}</h2>
            <p>{t("set.localDesc")}</p>
          </div>
        </div>

        <div className="profile-settings-shortcut" style={{ marginBottom: 12 }}>
          <div style={{ minWidth: 0 }}>
            <strong>{t("set.localCount", { count: localTracks.length })}</strong>
            <span className="muted-text">
              {(settings.localMusicDirs ?? []).length > 0
                ? t("set.localFoldersCount", { count: settings.localMusicDirs.length })
                : t("set.localAllDevice")}
            </span>
          </div>
          <button
            type="button"
            className="secondary-btn"
            onClick={() => navigate({ page: "localFiles" })}
          >
            {t("set.localOpen")}
          </button>
        </div>

        {(settings.localMusicDirs ?? []).length > 0 && (
          <div className="toggle-list" style={{ marginBottom: 12 }}>
            {settings.localMusicDirs.map((dir) => (
              <div key={dir} className="toggle-row" style={{ gap: 8 }}>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <strong
                    title={dir}
                    style={{
                      display: "block",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {formatLocalDirLabel(dir)}
                  </strong>
                </div>
                <button
                  type="button"
                  className="icon-btn-sm"
                  aria-label={t("set.localRemoveFolder")}
                  title={t("set.localRemoveFolder")}
                  disabled={scanningLocal}
                  onClick={() => void handleRemoveLocalFolder(dir)}
                >
                  <Trash2 size={15} />
                </button>
              </div>
            ))}
          </div>
        )}

        <div className="auth-actions" style={{ flexWrap: "wrap" }}>
          <button
            type="button"
            className="secondary-btn"
            disabled={scanningLocal}
            onClick={() => void handleAddLocalFolder()}
          >
            <FolderPlus size={15} /> {t("set.localAddFolder")}
          </button>
          <button
            type="button"
            className="primary-btn"
            disabled={scanningLocal}
            onClick={() => void runLocalScan()}
          >
            <RefreshCw size={15} className={scanningLocal ? "spin" : ""} />
            {scanningLocal
              ? t("set.localScanning")
              : diagnostics?.platform === "android" && (settings.localMusicDirs ?? []).length === 0
                ? t("set.localScanDevice")
                : t("set.localScanNow")}
          </button>
        </div>
      </section>

      {/* Color Palettes */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Palette size={18} />
          </span>
          <div>
            <h2>{t("set.themeTitle")}</h2>
            <p>{t("set.themeDesc")}</p>
          </div>
        </div>

        <div className="theme-choice-grid">
          {themePalettes.map((p) => (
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
            <h2>{t("set.playerStyleTitle")}</h2>
            <p>{t("set.playerStyleDesc")}</p>
          </div>
        </div>

        <div className="player-mode-switch" role="tablist" aria-label={t("skin.modeAria")}>
          <button
            type="button"
            role="tab"
            aria-selected={playerMode === "mp3"}
            className="player-mode-btn"
            onClick={() => {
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
              setPlayerMode("spotify");
              showToast(t("sp.modernActiveToast"));
            }}
          >
            <strong>{t("skin.modeModernTitle")}</strong>
            <span>{t("set.modernShortDesc")}</span>
          </button>
        </div>

        <div className="skin-grid">
          {MP3_SKINS.map((skin) => {
            const localized = skinCopy[skin.id];
            const title = localized?.title ?? skin.title;
            const subtitle = localized?.subtitle ?? skin.subtitle;
            const tag = localized?.tag ?? skin.tag;
            return (
              <button
                key={skin.id}
                type="button"
                className="skin-card"
                data-active={playerMode === "mp3" && mp3Skin === skin.id}
                onClick={() => {
                  setPlayerMode("mp3");
                  setMp3Skin(skin.id);
                  showToast(t("skin.selectedToast", { title }));
                }}
              >
                <div className="skin-mini-preview" style={{ background: skin.shellBg }}>
                  <span className="skin-mini-tag">{tag}</span>
                  <img
                    src={SKIN_ARTWORK[skin.id]}
                    alt={title}
                    className="skin-mini-art"
                    loading="lazy"
                  />
                </div>
                <strong>{title}</strong>
                <span>{subtitle}</span>
              </button>
            );
          })}
        </div>
      </section>

      {/* Playback & Offline */}
      <section className="settings-group">
        <div className="settings-group-head">
          <span className="settings-icon-badge">
            <Volume2 size={18} />
          </span>
          <div>
            <h2>{t("set.playbackTitle")}</h2>
            <p>{t("set.playbackDesc")}</p>
          </div>
        </div>

        <div className="settings-grid">
          <label className="field">
            <span>{t("set.audioQuality")}</span>
            <select
              value={settings.audioQuality}
              onChange={(e) => void patchSetting({ audioQuality: e.target.value }, t("set.qualityToast"))}
            >
              <option value="best">{t("set.qualityBest")}</option>
              <option value="high">{t("set.qualityHigh")}</option>
              <option value="medium">{t("set.qualityMedium")}</option>
            </select>
          </label>

          <label className="field">
            <span>{t("set.defaultShuffle")}</span>
            <select
              value={settings.shufflePreference}
              onChange={(e) =>
                void patchSetting({ shufflePreference: e.target.value as ShuffleMode })
              }
            >
              <option value="classic">{t("set.shuffleClassic")}</option>
              <option value="fewer_repeats">{t("set.shuffleLess")}</option>
              <option value="smart_shuffle">{t("set.shuffleSmart")}</option>
            </select>
          </label>
        </div>

        <div className="toggle-list">
          <label className="toggle-row">
            <div>
              <strong>{t("set.autoDlTitle")}</strong>
              <span>{t("set.autoDlDesc")}</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.autoDownloadLiked}
              onChange={(e) =>
                void patchSetting(
                  { autoDownloadLiked: e.target.checked },
                  e.target.checked ? t("set.autoDlOn") : t("set.autoDlOff"),
                )
              }
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>{t("set.dlWifiTitle")}</strong>
              <span>{t("set.dlWifiDesc")}</span>
            </div>
            <input
              type="checkbox"
              className="spotmel-switch"
              checked={settings.downloadOnlyWifi}
              onChange={(e) =>
                void patchSetting(
                  { downloadOnlyWifi: e.target.checked },
                  e.target.checked ? t("set.dlWifiOn") : t("set.dlWifiOff"),
                )
              }
            />
          </label>

          <label className="toggle-row">
            <div>
              <strong>{t("set.offlineTitle")}</strong>
              <span>{t("set.offlineDesc")}</span>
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
              <strong>{t("set.autoplayTitle")}</strong>
              <span>{t("set.autoplayDesc")}</span>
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
              <strong>{t("set.gaplessTitle")}</strong>
              <span>{t("set.gaplessDesc")}</span>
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
              <strong>{t("set.normalizeTitle")}</strong>
              <span>{t("set.normalizeDesc")}</span>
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
                <strong>{t("set.trayTitle")}</strong>
                <span>{t("set.trayDesc")}</span>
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
            <span>{t("set.crossfade")}</span>
            <strong className="tabular-num">
              {settings.crossfadeSecs <= 0
                ? t("set.off")
                : `${Math.min(12, settings.crossfadeSecs)}s`}
            </strong>
          </div>
          <input
            type="range"
            className="spotmel-slider"
            min={0}
            max={12}
            step={1}
            value={Math.min(12, settings.crossfadeSecs)}
            style={{ "--slider-progress": `${(Math.min(12, settings.crossfadeSecs) / 12) * 100}%` } as CSSProperties}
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
            <h2>{t("set.eqTitle")}</h2>
            <p>{t("set.eqDesc")}</p>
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
                  t("set.eqToast", { name: presetName }),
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
                  aria-label={t("set.eqBandAria", { freq })}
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
            <h2>{t("set.engineTitle")}</h2>
            <p>{t("set.platform", { name: diagnostics?.platform ?? "..." })}</p>
          </div>
        </div>

        <div className="diag-grid">
          <div>
            <span className="muted-label">{t("set.extractor")}</span>
            <strong>{diagnostics?.ytDlpVersion ?? "NewPipeExtractor"}</strong>
          </div>
          <div>
            <span className="muted-label">{t("set.audioEngine")}</span>
            <strong>
              {diagnostics?.platform === "android"
                ? "ExoPlayer Media3"
                : diagnostics?.mpvAvailable
                  ? t("set.mpvOk")
                  : t("set.mpvMissing")}
            </strong>
          </div>
          <div>
            <span className="muted-label">{t("set.cache")}</span>
            <code>{diagnostics?.cacheDir ?? ""}</code>
          </div>
          <div>
            <span className="muted-label">{t("set.version")}</span>
            <strong>v{updateInfo?.currentVersion ?? APP_VERSION}</strong>
          </div>
        </div>

        <div className="auth-actions">
          <button
            type="button"
            className="secondary-btn"
            disabled={!updateInfo?.hasUpdate && checkingUpdate}
            onClick={() => {
              if (updateInfo?.hasUpdate) {
                openUpdateModal();
              } else {
                void checkForUpdates(true);
              }
            }}
          >
            <RefreshCw size={15} className={!updateInfo?.hasUpdate && checkingUpdate ? "spin" : ""} />
            {!updateInfo?.hasUpdate && checkingUpdate
              ? t("set.checkingUpdates")
              : updateInfo?.hasUpdate
                ? t("set.updateAvailable", { ver: updateInfo.latestVersion })
                : t("set.checkUpdates")}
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
                  showToast(msg || t("set.ytDlpUpdated"));
                } catch (e) {
                  showToast(String(e));
                } finally {
                  setUpdatingYtDlp(false);
                }
              }}
            >
              <RefreshCw size={15} className={updatingYtDlp ? "spin" : ""} />
              {updatingYtDlp ? t("set.updatingYtDlp") : t("set.updateYtDlp")}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
