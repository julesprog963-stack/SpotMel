import { useEffect, useRef, useState, type ChangeEvent, type CSSProperties, type FormEvent } from "react";
import {
  Camera,
  Check,
  ChevronLeft,
  Clock,
  Disc3,
  Download,
  Edit3,
  Flame,
  Heart,
  Music2,
  Play,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import discoBallImg from "../assets/profile/disco_ball.webp";
import vinylDiscImg from "../assets/profile/vinyl_disc.webp";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { ProfileStats, StatsRange } from "../types";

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

export function ProfileView() {
  const { t } = useT();
  const { settings, goBack, setPlayerState, showToast } = useSpotMelStore();

  const [range, setRange] = useState<StatsRange>("30d");
  const [stats, setStats] = useState<ProfileStats | null>(null);
  const [loading, setLoading] = useState(true);

  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [draftName, setDraftName] = useState("");
  const [draftBio, setDraftBio] = useState("");
  const [draftAvatar, setDraftAvatar] = useState<string | null>(null);
  const [clearAvatar, setClearAvatar] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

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

  const auraCover =
    stats?.topTracks[0]?.track.coverUrl ||
    stats?.topAlbums[0]?.coverUrl ||
    displayAvatar ||
    null;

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

  const rangeTabs: { id: StatsRange; label: string }[] = [
    { id: "7d", label: t("prof.range7d") },
    { id: "30d", label: t("prof.range30d") },
    { id: "all", label: t("prof.rangeAll") },
  ];

  const previewAvatar = clearAvatar
    ? settings?.spotifyUserImage || null
    : draftAvatar || displayAvatar;

  return (
    <div className="view-stack profile-wall-view">
      <div className="profile-top-actions">
        <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <span className="profile-top-eyebrow">{t("prof.wallEyebrow")}</span>
        <button type="button" className="secondary-btn profile-edit-pill" onClick={openEditor}>
          <Edit3 size={14} /> {t("prof.editBtn")}
        </button>
      </div>

      {/* Animated Wall Hero with 3D Studio Ornaments */}
      <section
        className="profile-wall-hero"
        style={
          auraCover
            ? ({ "--wall-cover": `url("${auraCover}")` } as CSSProperties)
            : undefined
        }
      >
        <div className="profile-wall-aura" aria-hidden="true" />
        <img
          src={discoBallImg}
          alt=""
          aria-hidden="true"
          className="profile-3d-disco"
        />
        <img
          src={vinylDiscImg}
          alt=""
          aria-hidden="true"
          className="profile-3d-vinyl"
        />

        <div className="profile-hero-content">
          <div className="profile-avatar-frame">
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
          </div>

          <div className="profile-identity">
            <div className="profile-badges-row">
              <span className="profile-mode-badge">
                <Sparkles size={12} />
                {settings?.spotifyLoggedIn ? t("prof.badgeSynced") : t("prof.badgeLocal")}
              </span>
              {stats && (
                <span className="profile-vibe-chip">
                  {vibeLabel}
                </span>
              )}
            </div>
            <h1>{displayName}</h1>
            <p className="profile-bio">{displayBio}</p>
          </div>
        </div>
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

      {/* Wrapped Range Switcher */}
      <div className="profile-range-bar" role="tablist" aria-label={t("prof.wrappedAria")}>
        <div>
          <h2>{t("prof.wrappedTitle")}</h2>
          <p>{t("prof.wrappedSub")}</p>
        </div>
        <div className="profile-range-pills">
          {rangeTabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={range === tab.id}
              className="chip"
              onClick={() => setRange(tab.id)}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>

      {loading && !stats ? (
        <div className="profile-loading-box">
          <div className="spinner-xs" /> {t("prof.loadingStats")}
        </div>
      ) : (
        <>
          {/* Wrapped Bento KPIs */}
          <section className="wrapped-bento-grid">
            <div className="wrapped-kpi-card accent-card">
              <span className="wrapped-kpi-label">
                <Clock size={14} /> {t("prof.kpiMinutes")}
              </span>
              <strong>{stats?.totalMinutes ?? 0}</strong>
              <small>
                {stats && stats.totalMinutes >= 60
                  ? t("prof.kpiHoursHint", {
                      hours: (stats.totalMinutes / 60).toFixed(1),
                    })
                  : t("prof.kpiMinutesHint")}
              </small>
            </div>

            <div className="wrapped-kpi-card">
              <span className="wrapped-kpi-label">
                <Music2 size={14} /> {t("prof.kpiPlays")}
              </span>
              <strong>{stats?.totalPlays ?? 0}</strong>
              <small>{t("prof.kpiUniqueTracks", { count: stats?.uniqueTracks ?? 0 })}</small>
            </div>

            <div className="wrapped-kpi-card">
              <span className="wrapped-kpi-label">
                <Sparkles size={14} /> {t("prof.kpiVibe")}
              </span>
              <strong className="wrapped-vibe-title">{vibeLabel}</strong>
              <small>
                {t("prof.kpiPeakHour", { hour: formatHourBadge(stats?.peakHour ?? 20) })}
              </small>
            </div>

            <div className="wrapped-kpi-card">
              <span className="wrapped-kpi-label">
                <Flame size={14} /> {t("prof.kpiStreak")}
              </span>
              <strong>{t("prof.kpiDaysVal", { count: stats?.streakDays ?? 0 })}</strong>
              <small>{t("prof.kpiActiveDays", { count: stats?.activeDays ?? 0 })}</small>
            </div>

            <div className="wrapped-kpi-card">
              <span className="wrapped-kpi-label">
                <Heart size={14} /> {t("prof.kpiLikes")}
              </span>
              <strong>{stats?.likedCount ?? 0}</strong>
              <small>{t("prof.kpiArtistsCount", { count: stats?.uniqueArtists ?? 0 })}</small>
            </div>

            <div className="wrapped-kpi-card">
              <span className="wrapped-kpi-label">
                <Download size={14} /> {t("prof.kpiOffline")}
              </span>
              <strong>{stats?.downloadedCount ?? 0}</strong>
              <small>{t("prof.kpiOfflineHint")}</small>
            </div>
          </section>

          {stats && stats.totalPlays === 0 ? (
            <section className="profile-empty-card">
              <Disc3 size={34} />
              <div>
                <strong>{t("prof.emptyTitle")}</strong>
                <p>{t("prof.emptyDesc")}</p>
              </div>
            </section>
          ) : (
            <>
              {/* Album Vinyl Wall */}
              {stats && stats.topAlbums.length > 0 && (
                <section className="shelf-section">
                  <h2>{t("prof.albumWallTitle")}</h2>
                  <div className="vinyl-album-wall">
                    {stats.topAlbums.map((alb, idx) => (
                      <div key={`${alb.name}-${idx}`} className="vinyl-album-card">
                        <div className="vinyl-sleeve-stage">
                          <img
                            src={vinylDiscImg}
                            alt=""
                            aria-hidden="true"
                            className="vinyl-sleeve-peeking"
                          />
                          <div className="vinyl-sleeve-cover">
                            {alb.coverUrl ? (
                              <img src={alb.coverUrl} alt={alb.name} loading="lazy" />
                            ) : (
                              <div className="card-art fallback">
                                <Disc3 size={30} />
                              </div>
                            )}
                            <span className="vinyl-play-pill">{alb.playCount}×</span>
                          </div>
                        </div>
                        <strong>{alb.name}</strong>
                        <span>{alb.artist}</span>
                      </div>
                    ))}
                  </div>
                </section>
              )}

              {/* Top Tracks */}
              {stats && stats.topTracks.length > 0 && (
                <section className="shelf-section">
                  <h2>{t("prof.topTracksTitle")}</h2>
                  <div className="wrapped-top-tracks">
                    {stats.topTracks.map((item, idx) => {
                      const tItem = item.track;
                      return (
                        <button
                          key={trackKey(tItem)}
                          type="button"
                          className="wrapped-track-row"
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
                          <span className="wrapped-rank">#{idx + 1}</span>
                          {tItem.coverUrl ? (
                            <img src={tItem.coverUrl} alt="" className="wrapped-track-art" />
                          ) : (
                            <div className="wrapped-track-art fallback">
                              <Disc3 size={18} />
                            </div>
                          )}
                          <div className="wrapped-track-meta">
                            <strong>{tItem.title}</strong>
                            <span>
                              {tItem.artists.map((a) => a.name).join(", ")}
                              {tItem.durationMs > 0 ? ` · ${formatDuration(tItem.durationMs)}` : ""}
                            </span>
                          </div>
                          <span className="wrapped-count-pill">
                            {t("prof.playsShort", { count: item.playCount })}
                          </span>
                          <Play size={15} fill="currentColor" className="wrapped-row-play" />
                        </button>
                      );
                    })}
                  </div>
                </section>
              )}

              {/* Top Artists */}
              {stats && stats.topArtists.length > 0 && (
                <section className="shelf-section">
                  <h2>{t("prof.topArtistsTitle")}</h2>
                  <div className="top-artist-strip">
                    {stats.topArtists.map((ar, idx) => (
                      <div key={`${ar.name}-${idx}`} className="top-artist-pill-card">
                        <div className="top-artist-avatar-wrap">
                          {ar.coverUrl ? (
                            <img src={ar.coverUrl} alt={ar.name} loading="lazy" />
                          ) : (
                            <span>{ar.name.slice(0, 1).toUpperCase()}</span>
                          )}
                        </div>
                        <strong>{ar.name}</strong>
                        <span>{t("prof.playsShort", { count: ar.playCount })}</span>
                      </div>
                    ))}
                  </div>
                </section>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}
