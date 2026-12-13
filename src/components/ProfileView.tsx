import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type CSSProperties,
  type FormEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import {
  Camera,
  Check,
  ChevronLeft,
  Clock,
  Crown,
  Disc3,
  Edit3,
  Flame,
  Heart,
  Lock,
  Music2,
  Play,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import discoBallImg from "../assets/profile/disco_ball.webp";
import starCharmImg from "../assets/profile/star_3d.webp";
import vinylDiscImg from "../assets/profile/vinyl_disc.webp";
import { api, formatDuration, trackKey } from "../api";
import { getMp3SkinCopy, getSceneGroups, getThemePalettes } from "../i18n";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { Mp3SkinId, ProfileStats, StatsRange, ThemeStyle } from "../types";
import { SpotMelSignature } from "./SplashScreen";
import { SKIN_ARTWORK } from "./hardware/skinAssets";
import { PIXEL_SCENE_ASSETS, type ConcretePixelScene } from "./hardware/PixelArtBackdrop";

const MONTH_SHORT_ES = ["Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic"];
const MONTH_SHORT_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTH_FULL_ES = [
  "Enero",
  "Febrero",
  "Marzo",
  "Abril",
  "Mayo",
  "Junio",
  "Julio",
  "Agosto",
  "Septiembre",
  "Octubre",
  "Noviembre",
  "Diciembre",
];
const MONTH_FULL_EN = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

async function resizeImageToDataUrl(file: File, maxSize = 256): Promise<string> {
  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Invalid image"));
      el.src = objectUrl;
    });

    const side = Math.min(img.naturalWidth || img.width, img.naturalHeight || img.height);
    const sx = Math.max(0, ((img.naturalWidth || img.width) - side) / 2);
    const sy = Math.max(0, ((img.naturalHeight || img.height) - side) / 2);

    const canvas = document.createElement("canvas");
    canvas.width = maxSize;
    canvas.height = maxSize;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas unavailable");
    ctx.drawImage(img, sx, sy, side, side, 0, 0, maxSize, maxSize);

    const webp = canvas.toDataURL("image/webp", 0.84);
    if (webp.startsWith("data:image/webp") && webp.length <= 320_000) {
      return webp;
    }
    return canvas.toDataURL("image/jpeg", 0.82);
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

function formatHourBadge(hour: number): string {
  const h = Math.max(0, Math.min(23, Math.floor(hour)));
  return `${h.toString().padStart(2, "0")}:00`;
}

function buildRadialWavePath(values: number[], cx: number, cy: number, baseR: number, amp: number): string {
  const maxVal = Math.max(1, ...values);
  const pts = Array.from({ length: 12 }, (_, i) => {
    const ratio = (values[i] ?? 0) / maxVal;
    const waveMod = ratio * 0.72 + 0.28 * (0.5 + 0.5 * Math.sin(i * 1.7));
    const r = baseR + waveMod * amp;
    const angle = ((i * 30 - 90) * Math.PI) / 180;
    return {
      x: cx + Math.cos(angle) * r,
      y: cy + Math.sin(angle) * r,
    };
  });

  // Smooth closed quadratic spline passing through midpoints
  let d = "";
  for (let i = 0; i < 12; i++) {
    const curr = pts[i];
    const next = pts[(i + 1) % 12];
    const midX = (curr.x + next.x) / 2;
    const midY = (curr.y + next.y) / 2;
    if (i === 0) {
      const prev = pts[11];
      d += `M ${(prev.x + curr.x) / 2} ${(prev.y + curr.y) / 2} `;
    }
    d += `Q ${curr.x} ${curr.y} ${midX} ${midY} `;
  }
  return `${d}Z`;
}

export function ProfileView() {
  const { t, language } = useT();
  const {
    settings,
    goBack,
    setPlayerState,
    showToast,
    mp3Skin,
    pixelScene,
    themeStyle,
    customBackgrounds,
  } = useSpotMelStore();

  const now = new Date();
  const currentYear = now.getFullYear();
  const currentMonthIdx = now.getMonth(); // 0..11 (Dec === 11)
  const isYearEndUnlocked = currentMonthIdx === 11;

  const [range, setRange] = useState<StatsRange>("all");
  const [stats, setStats] = useState<ProfileStats | null>(null);
  const [loading, setLoading] = useState(true);

  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [draftName, setDraftName] = useState("");
  const [draftBio, setDraftBio] = useState("");
  const [draftAvatar, setDraftAvatar] = useState<string | null>(null);
  const [clearAvatar, setClearAvatar] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);

  // Spring + pendulum physics state stored in ref for 60fps zero-rerender animation
  const physicsRef = useRef({
    angles: [-10, 14, -12, 9],
    angVel: [28, -24, 32, -20],
    dropY: [-135, -155, -145, -165],
    dropVel: [0, 0, 0, 0],
    tiltX: 0,
    tiltY: 0,
    targetTiltX: 0,
    targetTiltY: 0,
    gravityBias: 0,
    lastAccelX: 0,
  });

  const displayName = settings?.localUserName || settings?.spotifyUserName || "SpotMel";
  const displayBio = settings?.localUserBio || t("prof.defaultBio");
  const displayAvatar = settings?.localUserAvatar || settings?.spotifyUserImage || null;
  const userInitial = displayName.slice(0, 1).toUpperCase();

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    api
      .getProfileStats(range)
      .then((res) => {
        if (!cancelled) {
          setStats(res);
          setLoading(false);
        }
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [range]);

  // Real 60fps ceiling drop-in + damped pendulum physics + phone shake/tilt listeners
  useEffect(() => {
    const reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    const p = physicsRef.current;
    if (reducedMotion) {
      p.dropY = [0, 0, 0, 0];
      p.angles = [0, 0, 0, 0];
      return;
    }

    p.dropY = [-135, -155, -145, -165];
    p.dropVel = [0, 0, 0, 0];
    p.angles = [-11, 15, -13, 10];
    p.angVel = [36, -28, 34, -22];

    const omegas = [3.1, 4.0, 3.6, 4.4];
    const damping = [0.991, 0.989, 0.99, 0.988];

    const handleOrientation = (ev: DeviceOrientationEvent) => {
      if (typeof ev.gamma === "number") {
        const g = Math.max(-35, Math.min(35, ev.gamma));
        p.gravityBias = g * 0.48;
        p.targetTiltY = Math.max(-14, Math.min(14, g * 0.4));
      }
      if (typeof ev.beta === "number") {
        const b = Math.max(-30, Math.min(30, ev.beta - 35));
        p.targetTiltX = Math.max(-12, Math.min(12, -b * 0.35));
      }
    };

    const handleMotion = (ev: DeviceMotionEvent) => {
      const acc = ev.acceleration ?? ev.accelerationIncludingGravity;
      if (!acc) return;
      const ax = acc.x ?? 0;
      const dx = ax - p.lastAccelX;
      p.lastAccelX = ax;
      const impulse = Math.max(-9, Math.min(9, dx));
      if (Math.abs(impulse) > 0.35) {
        p.angVel[0] += impulse * 11;
        p.angVel[1] += impulse * 14;
        p.angVel[2] += impulse * 12;
        p.angVel[3] += impulse * 15;
      }
    };

    window.addEventListener("deviceorientation", handleOrientation, { passive: true });
    window.addEventListener("devicemotion", handleMotion, { passive: true });

    let rafId = 0;
    let lastT = performance.now();

    const step = (nowMs: number) => {
      const dt = Math.min(0.032, Math.max(0.008, (nowMs - lastT) / 1000));
      lastT = nowMs;

      for (let i = 0; i < 4; i++) {
        // Spring drop from ceiling (bounce settles smoothly at 0)
        const dropForce = -170 * p.dropY[i] - 13 * p.dropVel[i];
        p.dropVel[i] += dropForce * dt;
        p.dropY[i] += p.dropVel[i] * dt;

        // Pendulum angular spring around gravityBias
        const w = omegas[i];
        const angAccel = -(w * w) * (p.angles[i] - p.gravityBias);
        p.angVel[i] = (p.angVel[i] + angAccel * dt) * damping[i];
        p.angles[i] = Math.max(-34, Math.min(34, p.angles[i] + p.angVel[i] * dt));
      }

      p.tiltX += (p.targetTiltX - p.tiltX) * 0.12;
      p.tiltY += (p.targetTiltY - p.tiltY) * 0.12;

      const el = stageRef.current;
      if (el) {
        el.style.setProperty("--pend-a0", `${p.angles[0].toFixed(2)}deg`);
        el.style.setProperty("--pend-a1", `${p.angles[1].toFixed(2)}deg`);
        el.style.setProperty("--pend-a2", `${p.angles[2].toFixed(2)}deg`);
        el.style.setProperty("--pend-a3", `${p.angles[3].toFixed(2)}deg`);
        el.style.setProperty("--drop-y0", `${p.dropY[0].toFixed(1)}px`);
        el.style.setProperty("--drop-y1", `${p.dropY[1].toFixed(1)}px`);
        el.style.setProperty("--drop-y2", `${p.dropY[2].toFixed(1)}px`);
        el.style.setProperty("--drop-y3", `${p.dropY[3].toFixed(1)}px`);
        el.style.setProperty("--frame-rx", `${p.tiltX.toFixed(2)}deg`);
        el.style.setProperty("--frame-ry", `${p.tiltY.toFixed(2)}deg`);
      }

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("deviceorientation", handleOrientation);
      window.removeEventListener("devicemotion", handleMotion);
    };
  }, []);

  const impulseCharm = (idx: number, dir = 1) => {
    const p = physicsRef.current;
    p.angVel[idx] += dir * (48 + idx * 7);
    p.dropVel[idx] += 85;
  };

  const handleWallPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.pointerType === "touch") return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const nx = (e.clientX - rect.left) / rect.width - 0.5;
    const ny = (e.clientY - rect.top) / rect.height - 0.5;
    physicsRef.current.targetTiltY = nx * 16;
    physicsRef.current.targetTiltX = -ny * 12;
  };

  const resetWallTilt = () => {
    physicsRef.current.targetTiltX = 0;
    physicsRef.current.targetTiltY = 0;
  };

  const openEditor = () => {
    setDraftName(settings?.localUserName || settings?.spotifyUserName || "");
    setDraftBio(settings?.localUserBio || "");
    setDraftAvatar(settings?.localUserAvatar || null);
    setClearAvatar(false);
    setEditing(true);
  };

  const handleAvatarPick = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const dataUrl = await resizeImageToDataUrl(file, 256);
      setDraftAvatar(dataUrl);
      setClearAvatar(false);
    } catch {
      showToast(t("prof.avatarErr"));
    }
  };

  const handleSaveProfile = async (e: FormEvent) => {
    e.preventDefault();
    if (saving) return;
    setSaving(true);
    try {
      const updated = await api.updateLocalProfile({
        name: draftName,
        bio: draftBio,
        avatarDataUrl: clearAvatar ? null : draftAvatar,
        clearAvatar,
      });
      useSpotMelStore.setState({ settings: updated });
      setEditing(false);
      showToast(t("prof.savedToast"));
    } catch (err) {
      showToast(String(err));
    } finally {
      setSaving(false);
    }
  };

  // Resolve top SpotMel favorites (fallback to active choices when newly tracking)
  const resolvedSkinId = ((stats?.topMp3Skin as Mp3SkinId | undefined) &&
  stats?.topMp3Skin &&
  stats.topMp3Skin in SKIN_ARTWORK
    ? stats.topMp3Skin
    : mp3Skin) as Mp3SkinId;
  const skinCopyMap = getMp3SkinCopy(language);
  const topSkinInfo = skinCopyMap[resolvedSkinId] ?? skinCopyMap.atomic;
  const topSkinArt = SKIN_ARTWORK[resolvedSkinId] ?? SKIN_ARTWORK.atomic;

  const sceneLookup = useMemo(() => {
    const map: Record<string, { title: string; img: string }> = {};
    for (const grp of getSceneGroups(language)) {
      for (const sc of grp.scenes) {
        const asset = PIXEL_SCENE_ASSETS[sc.id as ConcretePixelScene];
        if (asset) map[sc.id] = { title: sc.title, img: asset };
      }
    }
    return map;
  }, [language]);

  const rawSceneKey = stats?.topBackdrop || pixelScene;
  const topScenePreview = (() => {
    if (rawSceneKey in sceneLookup) return sceneLookup[rawSceneKey];
    if (rawSceneKey.startsWith("custom:")) {
      const id = rawSceneKey.slice("custom:".length);
      const found = customBackgrounds.find((b) => b.id === id);
      if (found) return { title: found.name || t("prof.cardSceneCustom"), img: found.url };
    }
    if (rawSceneKey === "auto") {
      return { title: t("prof.cardSceneDefault"), img: PIXEL_SCENE_ASSETS.rain };
    }
    return { title: t("prof.cardSceneDefault"), img: PIXEL_SCENE_ASSETS.lake };
  })();

  const topThemeId = (stats?.topTheme || themeStyle) as ThemeStyle;
  const themePalette =
    getThemePalettes(language).find((p) => p.id === topThemeId) ?? getThemePalettes(language)[0];

  const topSong = stats?.topTracks[0] ?? null;
  const topArtist = stats?.topArtists[0] ?? null;
  const topAlbum = stats?.topAlbums[0] ?? null;

  const albumArtUrl = topAlbum?.coverUrl || topSong?.track.coverUrl || displayAvatar || null;
  const songVinylUrl = topSong?.track.coverUrl || topAlbum?.coverUrl || displayAvatar || null;

  const monthlyPlays =
    stats?.monthlyPlays && stats.monthlyPlays.length === 12
      ? stats.monthlyPlays
      : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const peakMonthIdx = monthlyPlays.reduce(
    (best, val, idx, arr) => (val > arr[best] ? idx : best),
    currentMonthIdx,
  );
  const monthLabels = language === "en" ? MONTH_SHORT_EN : MONTH_SHORT_ES;
  const monthFullLabels = language === "en" ? MONTH_FULL_EN : MONTH_FULL_ES;

  const outerWavePath = useMemo(
    () => buildRadialWavePath(monthlyPlays, 140, 140, 74, 42),
    [monthlyPlays],
  );
  const innerWavePath = useMemo(
    () => buildRadialWavePath(monthlyPlays.map((v, i) => v + ((i % 3) + 1)), 140, 140, 62, 26),
    [monthlyPlays],
  );

  const vibeLabel =
    stats?.vibeCode === "night_owl"
      ? t("prof.vibeNightOwl")
      : stats?.vibeCode === "early_bird"
        ? t("prof.vibeEarlyBird")
        : stats?.vibeCode === "explorer"
          ? t("prof.vibeExplorer")
          : stats?.vibeCode === "nonstop"
            ? t("prof.vibeNonstop")
            : t("prof.vibeChill");

  const activePeriodLabel = (() => {
    if (range === "all") return t("prof.rangeAll");
    if (range.startsWith("year:")) return t("prof.rangeYear", { year: range.slice(5) });
    if (range.startsWith("month:")) {
      const [y, mStr] = range.slice(6).split("-");
      const mIdx = Math.max(0, Math.min(11, Number(mStr) - 1));
      return `${monthFullLabels[mIdx]} ${y}`;
    }
    return t("prof.rangeAll");
  })();

  const previewAvatar = clearAvatar
    ? settings?.spotifyUserImage || null
    : draftAvatar || displayAvatar;

  return (
    <div
      ref={stageRef}
      className="view-stack profile-wall-view"
      onPointerMove={handleWallPointerMove}
      onPointerLeave={resetWallTilt}
    >
      <div className="profile-top-actions">
        <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <span className="profile-top-eyebrow">{t("prof.wallEyebrow")}</span>
        <button type="button" className="secondary-btn profile-edit-pill" onClick={openEditor}>
          <Edit3 size={14} /> {t("prof.editBtn")}
        </button>
      </div>

      {/* Physical Animated Room Stage (Matches Hand-Drawn Sketch) */}
      <section
        className="profile-stage-wall"
        style={
          albumArtUrl
            ? ({ "--wall-cover": `url("${albumArtUrl}")` } as CSSProperties)
            : undefined
        }
      >
        <div className="profile-wall-aura" aria-hidden="true" />

        {/* Ceiling Hanging 3D Ornaments + Center 3D Framed MP3 Shadowbox */}
        <div className="profile-ceiling-row">
          <button
            type="button"
            className="hanging-charm charm-disco"
            aria-label="Disco ball 3D"
            onClick={() => impulseCharm(0, 1)}
          >
            <span className="charm-cord" style={{ height: "54px" }} />
            <img src={discoBallImg} alt="" className="charm-img-disco" />
          </button>

          <button
            type="button"
            className="hanging-charm charm-star-a"
            aria-label="Star 3D"
            onClick={() => impulseCharm(1, -1)}
          >
            <span className="charm-cord" style={{ height: "34px" }} />
            <img src={starCharmImg} alt="" className="charm-img-star" />
          </button>

          {/* Center 3D Photo Shadowbox Framing Favorite MP3 Player (Landing Style) */}
          <div
            className="mp3-shadowbox-3d"
            onClick={() => impulseCharm(0, -1)}
            title={topSkinInfo.title}
          >
            <div className="mp3-shadowbox-matte">
              <img src={topScenePreview.img} alt="" className="mp3-shadowbox-bg" />
              <div className="mp3-shadowbox-scrim" />
              <img src={topSkinArt} alt={topSkinInfo.title} className="mp3-shadowbox-player" />
              <span className="frame-3d-tag">{t("prof.mp3FrameLabel")}</span>
            </div>
          </div>

          <button
            type="button"
            className="hanging-charm charm-star-b"
            aria-label="Star 3D"
            onClick={() => impulseCharm(2, 1)}
          >
            <span className="charm-cord" style={{ height: "44px" }} />
            <img src={starCharmImg} alt="" className="charm-img-star sm" />
          </button>

          <button
            type="button"
            className="hanging-charm charm-star-c"
            aria-label="Star 3D"
            onClick={() => impulseCharm(3, -1)}
          >
            <span className="charm-cord" style={{ height: "28px" }} />
            <img src={starCharmImg} alt="" className="charm-img-star xs" />
          </button>
        </div>

        {/* Centered Profile Trio: [3D #1 Album Frame]  [Centered Photo + Name]  [3D #1 Song Vinyl] */}
        <div className="profile-trio-row">
          <div className="profile-trio-side">
            <div className="album-frame-3d" title={topAlbum?.name || t("prof.albumFrameLabel")}>
              <div className="album-frame-inner">
                {albumArtUrl ? (
                  <img src={albumArtUrl} alt={topAlbum?.name || ""} />
                ) : (
                  <div className="frame-fallback">
                    <Disc3 size={28} />
                  </div>
                )}
              </div>
              <span className="trio-caption">
                {topAlbum?.name || t("prof.albumFrameLabel")}
              </span>
              <span className="trio-sub">{t("prof.albumFrameLabel")}</span>
            </div>
          </div>

          <div className="profile-trio-center">
            <button
              type="button"
              className="profile-avatar-ring"
              aria-label={t("prof.changePhoto")}
              onClick={openEditor}
            >
              {displayAvatar ? (
                <img src={displayAvatar} alt={displayName} className="profile-avatar-img" />
              ) : (
                <span className="profile-avatar-initial">{userInitial}</span>
              )}
              <span className="profile-avatar-cam" aria-hidden="true">
                <Camera size={14} />
              </span>
            </button>
            <h1 className="profile-centered-name">{displayName}</h1>
            <p className="profile-centered-bio">{displayBio}</p>
            <div className="profile-badges-row center">
              <span className="profile-mode-badge">
                <Sparkles size={11} />
                {settings?.spotifyLoggedIn ? t("prof.badgeSynced") : t("prof.badgeLocal")}
              </span>
              <span className="profile-vibe-chip">{vibeLabel}</span>
            </div>
          </div>

          <div className="profile-trio-side">
            <button
              type="button"
              className="vinyl-record-3d-btn"
              title={topSong?.track.title || t("prof.vinylLabel")}
              onClick={() => {
                if (topSong) {
                  void api
                    .playContext([topSong.track], 0, t("prof.topTracksTitle"))
                    .then(setPlayerState);
                }
              }}
            >
              <div className="vinyl-disc-stage">
                <img src={vinylDiscImg} alt="" className="vinyl-disc-spin" />
                <div className="vinyl-center-label">
                  {songVinylUrl ? (
                    <img src={songVinylUrl} alt={topSong?.track.title || ""} />
                  ) : (
                    <Music2 size={18} />
                  )}
                </div>
              </div>
              <span className="trio-caption">
                {topSong?.track.title || t("prof.vinylLabel")}
              </span>
              <span className="trio-sub">{t("prof.vinylLabel")}</span>
            </button>
          </div>
        </div>

        <p className="profile-physics-hint">{t("prof.shakeHint")}</p>
      </section>

      {/* Inline Profile Editor */}
      {editing && (
        <form className="profile-edit-panel" onSubmit={(e) => void handleSaveProfile(e)}>
          <div className="profile-edit-head">
            <h3>{t("prof.editTitle")}</h3>
            <button
              type="button"
              className="icon-btn-sm"
              aria-label={t("app.nav.close")}
              onClick={() => setEditing(false)}
            >
              <X size={16} />
            </button>
          </div>

          <div className="profile-edit-avatar-row">
            <div className="profile-edit-thumb">
              {previewAvatar ? (
                <img src={previewAvatar} alt={displayName} />
              ) : (
                <span>{(draftName || "S").slice(0, 1).toUpperCase()}</span>
              )}
            </div>
            <div className="profile-edit-photo-btns">
              <input
                ref={fileInputRef}
                type="file"
                accept="image/*"
                hidden
                onChange={(e) => void handleAvatarPick(e)}
              />
              <button
                type="button"
                className="secondary-btn"
                onClick={() => fileInputRef.current?.click()}
              >
                <Camera size={15} /> {t("prof.pickPhoto")}
              </button>
              {(draftAvatar || settings?.localUserAvatar) && !clearAvatar && (
                <button
                  type="button"
                  className="ghost-danger-btn"
                  onClick={() => {
                    setDraftAvatar(null);
                    setClearAvatar(true);
                  }}
                >
                  <Trash2 size={14} /> {t("prof.removePhoto")}
                </button>
              )}
            </div>
          </div>

          <div className="profile-edit-fields">
            <label className="field">
              <span>{t("prof.nameLabel")}</span>
              <input
                type="text"
                maxLength={40}
                value={draftName}
                onChange={(e) => setDraftName(e.target.value)}
                placeholder={t("prof.namePlaceholder")}
              />
            </label>
            <label className="field">
              <span>{t("prof.bioLabel")}</span>
              <input
                type="text"
                maxLength={140}
                value={draftBio}
                onChange={(e) => setDraftBio(e.target.value)}
                placeholder={t("prof.bioPlaceholder")}
              />
            </label>
          </div>

          <div className="profile-edit-actions">
            <button type="button" className="secondary-btn" onClick={() => setEditing(false)}>
              {t("rp.cancel")}
            </button>
            <button type="submit" className="primary-btn" disabled={saving}>
              <Check size={15} /> {saving ? t("prof.saving") : t("prof.saveBtn")}
            </button>
          </div>
        </form>
      )}

      {/* Monthly + Annual SpotMel Resumen Filter Strip */}
      <section className="resumen-filter-section" aria-label={t("prof.resumenAria")}>
        <div className="profile-range-bar">
          <div>
            <h2>{t("prof.resumenTitle")}</h2>
            <p>{t("prof.resumenSub")}</p>
          </div>
        </div>

        <div className="resumen-month-strip" role="tablist">
          <button
            type="button"
            role="tab"
            className="chip"
            aria-selected={range === "all"}
            onClick={() => setRange("all")}
          >
            {t("prof.rangeAll")}
          </button>

          <button
            type="button"
            role="tab"
            className="chip resumen-year-chip"
            data-locked={!isYearEndUnlocked}
            aria-selected={range === `year:${currentYear}`}
            onClick={() => {
              if (!isYearEndUnlocked) {
                showToast(t("prof.yearLockedToast"));
              }
              setRange(`year:${currentYear}`);
            }}
          >
            {isYearEndUnlocked ? <Crown size={13} /> : <Lock size={13} />}
            {t("prof.rangeYear", { year: currentYear })}
          </button>

          {monthLabels.map((mLabel, mIdx) => {
            const mm = String(mIdx + 1).padStart(2, "0");
            const val = `month:${currentYear}-${mm}`;
            const isFutureMonth = mIdx > currentMonthIdx;
            return (
              <button
                key={val}
                type="button"
                role="tab"
                className="chip"
                disabled={isFutureMonth}
                aria-selected={range === val}
                onClick={() => setRange(val)}
              >
                {mLabel}
              </button>
            );
          })}
        </div>
      </section>

      {range.startsWith("year:") && !isYearEndUnlocked ? (
        <section className="profile-empty-card year-locked-banner">
          <Lock size={30} />
          <div>
            <strong>{t("prof.yearLockedTitle", { year: range.slice(5) })}</strong>
            <p>{t("prof.yearLockedDesc")}</p>
          </div>
        </section>
      ) : loading && !stats ? (
        <div className="profile-loading-box">
          <div className="spinner-xs" /> {t("prof.loadingStats")}
        </div>
      ) : (
        <>
          {/* Swipeable SpotMel Resumen Story Carousel */}
          <div className="resumen-carousel">
            {/* 1. #1 Song Story Card */}
            <article className="resumen-story-card story-song">
              <div className="story-blob-bg" aria-hidden="true" />
              <span className="story-tag">{t("prof.cardSongTag")}</span>
              <div className="story-song-stage">
                <img src={vinylDiscImg} alt="" className="story-vinyl-halo" />
                {songVinylUrl ? (
                  <img src={songVinylUrl} alt={topSong?.track.title || ""} className="story-cover-main" />
                ) : (
                  <div className="story-cover-main fallback">
                    <Music2 size={38} />
                  </div>
                )}
              </div>
              <div className="story-card-foot">
                <h3>{topSong?.track.title || "SpotMel"}</h3>
                <p>
                  {topSong
                    ? `${topSong.track.artists.map((a) => a.name).join(", ")} · ${t("prof.playsShort", { count: topSong.playCount })}`
                    : t("prof.emptyDesc")}
                </p>
                {topSong && (
                  <button
                    type="button"
                    className="story-play-pill"
                    onClick={() =>
                      void api
                        .playContext([topSong.track], 0, t("prof.topTracksTitle"))
                        .then(setPlayerState)
                    }
                  >
                    <Play size={14} fill="currentColor" /> {t("prof.cardSongPlay")}
                  </button>
                )}
              </div>
            </article>

            {/* 2. #1 Artist + 12-Month Radial Wave Ring Card (Reference-inspired) */}
            <article className="resumen-story-card story-artist-wave">
              <span className="story-tag">{t("prof.cardArtistTag")}</span>
              <h3>{topArtist?.name || displayName}</h3>

              <div className="radial-wave-dial">
                <svg viewBox="0 0 280 280" className="radial-wave-svg" aria-hidden="true">
                  <defs>
                    <linearGradient id="spotmelWaveGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                      <stop offset="0%" stopColor="#ff4ecd" />
                      <stop offset="45%" stopColor="#ffbe0b" />
                      <stop offset="100%" stopColor="#3a86ff" />
                    </linearGradient>
                    <linearGradient id="spotmelWaveInner" x1="100%" y1="0%" x2="0%" y2="100%">
                      <stop offset="0%" stopColor="#00f5d4" stopOpacity="0.85" />
                      <stop offset="100%" stopColor="#8338ec" stopOpacity="0.85" />
                    </linearGradient>
                  </defs>
                  <path d={outerWavePath} fill="url(#spotmelWaveGrad)" opacity="0.92" />
                  <path d={innerWavePath} fill="url(#spotmelWaveInner)" opacity="0.72" />
                  <circle cx="140" cy="140" r="61" fill="rgba(12, 18, 28, 0.42)" />
                  {monthLabels.map((lbl, idx) => {
                    const rad = ((idx * 30 - 90) * Math.PI) / 180;
                    const lx = 140 + Math.cos(rad) * 53;
                    const ly = 140 + Math.sin(rad) * 53;
                    const isPeak = idx === peakMonthIdx;
                    return (
                      <text
                        key={lbl}
                        x={lx}
                        y={ly}
                        textAnchor="middle"
                        dominantBaseline="central"
                        className="radial-month-label"
                        data-peak={isPeak}
                        transform={`rotate(${idx * 30}, ${lx}, ${ly})`}
                      >
                        {lbl.toUpperCase()}
                      </text>
                    );
                  })}
                </svg>

                <div className="radial-artist-core">
                  {topArtist?.coverUrl ? (
                    <img src={topArtist.coverUrl} alt={topArtist.name} />
                  ) : (
                    <span>{(topArtist?.name || "S").slice(0, 1).toUpperCase()}</span>
                  )}
                </div>
              </div>

              <div className="story-card-foot">
                <p>
                  {t("prof.cardPeakMonth", { month: monthFullLabels[peakMonthIdx] })}
                </p>
              </div>
            </article>

            {/* 3. #1 Album Card */}
            <article className="resumen-story-card story-album">
              <span className="story-tag">{t("prof.cardAlbumTag")}</span>
              <div className="story-album-3d">
                {albumArtUrl ? (
                  <img src={albumArtUrl} alt={topAlbum?.name || ""} />
                ) : (
                  <div className="frame-fallback">
                    <Disc3 size={42} />
                  </div>
                )}
              </div>
              <div className="story-card-foot">
                <h3>{topAlbum?.name || t("prof.albumFrameLabel")}</h3>
                <p>
                  {topAlbum
                    ? `${topAlbum.artist} · ${t("prof.playsShort", { count: topAlbum.playCount })}`
                    : t("prof.emptyTitle")}
                </p>
              </div>
            </article>

            {/* 4. Minutes, Plays & Rhythm Card */}
            <article className="resumen-story-card story-rhythm">
              <span className="story-tag">{t("prof.cardTimeTag")}</span>
              <div className="story-big-num">
                <strong>{t("prof.cardTimeMins", { mins: stats?.totalMinutes ?? 0 })}</strong>
                <span>{vibeLabel}</span>
              </div>
              <div className="story-mini-pills">
                <span>
                  <Clock size={13} /> {t("prof.kpiPeakHour", { hour: formatHourBadge(stats?.peakHour ?? 20) })}
                </span>
                <span>
                  <Flame size={13} /> {t("prof.kpiDaysVal", { count: stats?.streakDays ?? 0 })}
                </span>
                <span>
                  <Heart size={13} /> {stats?.likedCount ?? 0}
                </span>
              </div>
            </article>

            {/* 5. SpotMel Favorite MP3 Shell Card */}
            <article className="resumen-story-card story-mp3">
              <span className="story-tag">{t("prof.cardMp3Tag")}</span>
              <div className="story-mp3-showcase">
                <img src={topSkinArt} alt={topSkinInfo.title} />
              </div>
              <div className="story-card-foot">
                <h3>{topSkinInfo.title}</h3>
                <p>
                  {topSkinInfo.subtitle}
                  {stats && stats.topMp3SkinCount > 0
                    ? ` · ${t("prof.cardMp3Uses", { count: stats.topMp3SkinCount })}`
                    : ""}
                </p>
              </div>
            </article>

            {/* 6. SpotMel Favorite Atmosphere & Theme Card */}
            <article className="resumen-story-card story-backdrop">
              <img src={topScenePreview.img} alt="" className="story-scene-bg" />
              <div className="story-scene-scrim" />
              <span className="story-tag">{t("prof.cardSceneTag")}</span>
              <div className="story-scene-badge">
                <span className="theme-dot" data-style={topThemeId} />
                {themePalette.title}
              </div>
              <div className="story-card-foot">
                <h3>{topScenePreview.title}</h3>
                <p>
                  {stats && stats.topBackdropCount > 0
                    ? t("prof.cardMp3Uses", { count: stats.topBackdropCount })
                    : t("prof.wallEyebrow")}
                </p>
              </div>
            </article>
          </div>

          {/* Final Summary Collector's Card ("resumen final ficha") */}
          <section className="collector-summary-card">
            <header className="collector-summary-head">
              <div className="collector-user-id">
                <div className="collector-avatar-mini">
                  {displayAvatar ? (
                    <img src={displayAvatar} alt={displayName} />
                  ) : (
                    <span>{userInitial}</span>
                  )}
                </div>
                <div>
                  <span className="collector-eyebrow">
                    {t("prof.summaryTitle")} · {activePeriodLabel}
                  </span>
                  <h2>{displayName}</h2>
                </div>
              </div>
              <SpotMelSignature className="collector-brand-sig" />
            </header>

            <div className="collector-kpis-row">
              <div>
                <span>{t("prof.kpiMinutes")}</span>
                <strong>{stats?.totalMinutes ?? 0}</strong>
              </div>
              <div>
                <span>{t("prof.kpiPlays")}</span>
                <strong>{stats?.totalPlays ?? 0}</strong>
              </div>
              <div>
                <span>{t("prof.kpiLikes")}</span>
                <strong>{stats?.likedCount ?? 0}</strong>
              </div>
              <div>
                <span>{t("prof.kpiOffline")}</span>
                <strong>{stats?.downloadedCount ?? 0}</strong>
              </div>
            </div>

            {stats && stats.totalPlays === 0 ? (
              <div className="profile-empty-card">
                <Disc3 size={28} />
                <div>
                  <strong>{t("prof.emptyTitle")}</strong>
                  <p>{t("prof.emptyDesc")}</p>
                </div>
              </div>
            ) : (
              <div className="collector-lists-grid">
                <div className="collector-list-col">
                  <h3>{t("prof.summaryTopTracks")}</h3>
                  <div className="collector-rank-list">
                    {stats?.topTracks.slice(0, 5).map((item, idx) => (
                      <button
                        key={trackKey(item.track)}
                        type="button"
                        className="collector-rank-row"
                        onClick={() =>
                          void api
                            .playContext(
                              stats.topTracks.map((x) => x.track),
                              idx,
                              t("prof.topTracksTitle"),
                            )
                            .then(setPlayerState)
                        }
                      >
                        <span className="resumen-rank">{idx + 1}</span>
                        {item.track.coverUrl ? (
                          <img src={item.track.coverUrl} alt="" className="collector-mini-art" />
                        ) : (
                          <div className="collector-mini-art fallback">
                            <Disc3 size={14} />
                          </div>
                        )}
                        <div className="resumen-track-meta">
                          <strong>{item.track.title}</strong>
                          <span>
                            {item.track.artists.map((a) => a.name).join(", ")}
                            {item.track.durationMs > 0 ? ` · ${formatDuration(item.track.durationMs)}` : ""}
                          </span>
                        </div>
                        <span className="resumen-count-pill">{item.playCount}×</span>
                      </button>
                    ))}
                  </div>
                </div>

                <div className="collector-list-col">
                  <h3>{t("prof.summaryTopArtists")}</h3>
                  <div className="collector-rank-list">
                    {stats?.topArtists.slice(0, 5).map((ar, idx) => (
                      <div key={`${ar.name}-${idx}`} className="collector-rank-row static">
                        <span className="resumen-rank">{idx + 1}</span>
                        {ar.coverUrl ? (
                          <img src={ar.coverUrl} alt="" className="collector-mini-art round" />
                        ) : (
                          <div className="collector-mini-art round fallback">
                            {ar.name.slice(0, 1).toUpperCase()}
                          </div>
                        )}
                        <div className="resumen-track-meta">
                          <strong>{ar.name}</strong>
                          <span>{t("prof.playsShort", { count: ar.playCount })}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            )}

            <footer className="collector-spotmel-footer">
              <div className="collector-pref-chip">
                <img src={topSkinArt} alt="" className="collector-pref-thumb" />
                <div>
                  <small>{t("prof.cardMp3Tag")}</small>
                  <strong>{topSkinInfo.title}</strong>
                </div>
              </div>
              <div className="collector-pref-chip">
                <img src={topScenePreview.img} alt="" className="collector-pref-thumb cover" />
                <div>
                  <small>{t("prof.cardSceneTag")}</small>
                  <strong>{topScenePreview.title}</strong>
                </div>
              </div>
            </footer>
          </section>
        </>
      )}
    </div>
  );
}
