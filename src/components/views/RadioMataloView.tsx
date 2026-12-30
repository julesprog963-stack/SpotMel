import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, Disc3, Heart, ListPlus, Loader2, Play, RefreshCw, X } from "lucide-react";
import { api, isTrackLiked, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { RadioMataloItem, RadioMataloStation, RadioMataloVibe } from "../../types";
import { CoverImage } from "../CoverImage";
import { RadioMixBar, useRadioLogoSrc } from "./RadioMataloCard";

const VIBES: RadioMataloVibe[] = ["mix", "new", "deep", "chill"];
const VIBE_LABELS = {
  mix: "radio.vibe.mix",
  new: "radio.vibe.new",
  deep: "radio.vibe.deep",
  chill: "radio.vibe.chill",
} as const;
const VIBE_DESCS = {
  mix: "radio.vibeDesc.mix",
  new: "radio.vibeDesc.new",
  deep: "radio.vibeDesc.deep",
  chill: "radio.vibeDesc.chill",
} as const;

function asVibe(raw: string | undefined): RadioMataloVibe {
  return raw === "new" || raw === "deep" || raw === "chill" ? raw : "mix";
}

export function RadioMataloView() {
  const { t } = useT();
  const logoSrc = useRadioLogoSrc();
  const {
    goBack,
    setPlayerState,
    showToast,
    refreshLibrary,
    toggleLike,
    likedKeys,
    likedSigs,
    player,
    networkOffline,
    settings,
  } = useSpotMelStore();

  const [vibe, setVibe] = useState<RadioMataloVibe>("mix");
  const [station, setStation] = useState<RadioMataloStation | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [savingPlaylist, setSavingPlaylist] = useState(false);

  const isOffline = networkOffline || Boolean(settings?.offlineMode);

  const loadStation = useCallback(
    async (targetVibe: RadioMataloVibe, force: boolean) => {
      if (force) setRefreshing(true);
      else setLoading(true);
      try {
        const res = await api.getRadioMatalo(targetVibe, force);
        setStation(res);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [showToast],
  );

  useEffect(() => {
    void loadStation(vibe, false);
  }, [vibe, loadStation]);

  const formatUpdatedAgo = (secs: number) => {
    if (secs < 90) return t("radio.updatedNow");
    if (secs < 3600) return t("radio.updatedMins", { mins: Math.floor(secs / 60) });
    return t("radio.updatedHours", { hours: Math.floor(secs / 3600) });
  };

  const formatReason = (item: RadioMataloItem) => {
    const arg = item.reasonArg?.trim();
    switch (item.reasonCode) {
      case "forgotten":
        return t("radio.reason.forgotten", { arg: arg || "21" });
      case "deep_cut":
        return arg
          ? t("radio.reason.deep_cut", { arg })
          : t("radio.reason.deep_cut_plain");
      case "new_artist":
        return arg
          ? t("radio.reason.new_artist", { arg })
          : t("radio.reason.new_artist_plain");
      case "similar_to":
        return arg ? t("radio.reason.similar_to", { arg }) : t("radio.bucket.similar");
      case "mood":
        return t("radio.reason.mood", { arg: t(VIBE_LABELS[asVibe(arg || vibe)]) });
      case "fav":
      default:
        return t("radio.reason.fav");
    }
  };

  const handlePlay = async (startIndex: number) => {
    if (!station || station.items.length === 0) return;
    try {
      const nextState = await api.playContext(
        station.items.map((it) => it.track),
        startIndex,
        t("radio.title"),
        "radio-matalo",
      );
      setPlayerState(nextState);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSavePlaylist = async () => {
    if (!station || station.items.length === 0 || savingPlaylist) return;
    setSavingPlaylist(true);
    try {
      const name = `${t("radio.title")} · ${t(VIBE_LABELS[vibe])}`;
      await api.createPlaylist(
        name,
        station.items.map((it) => it.track),
        false,
      );
      await refreshLibrary();
      showToast(t("radio.savedToast"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingPlaylist(false);
    }
  };

  const handleDismiss = async (item: RadioMataloItem) => {
    const key = trackKey(item.track);
    setStation((prev) => {
      if (!prev) return prev;
      const items = prev.items.filter((it) => trackKey(it.track) !== key);
      const counts = {
        favorite: items.filter((i) => i.bucket === "favorite").length,
        deepCut: items.filter((i) => i.bucket === "deep_cut").length,
        newArtist: items.filter((i) => i.bucket === "new_artist").length,
        similar: items.filter((i) => i.bucket === "similar").length,
      };
      return { ...prev, items, counts };
    });
    try {
      await api.dismissRadioTrack(key);
      showToast(t("radio.dismissedToast"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const counts = station?.counts ?? { favorite: 0, deepCut: 0, newArtist: 0, similar: 0 };
  const items = station?.items ?? [];

  return (
    <div className="view-stack radio-matalo-view">
      <div className="radio-view-topbar">
        <button type="button" className="icon-btn" aria-label={t("top.back")} onClick={goBack}>
          <ArrowLeft size={19} />
        </button>
        <div className="radio-view-top-actions">
          <button
            type="button"
            className="pill-btn"
            disabled={refreshing || isOffline}
            onClick={() => void loadStation(vibe, true)}
          >
            <RefreshCw size={14} className={refreshing ? "spin" : ""} />
            {t("radio.refresh")}
          </button>
        </div>
      </div>

      <section className="radio-view-hero">
        <div className="radio-matalo-glow" aria-hidden="true" />
        <img
          src={logoSrc}
          alt={t("radio.title")}
          className="radio-view-logo"
          width={287}
          height={225}
          decoding="async"
        />
        <div className="radio-view-hero-info">
          <span className="radio-live-pill" data-offline={isOffline || undefined}>
            <i className="radio-live-dot" aria-hidden="true" />
            {isOffline ? t("radio.offline") : t("radio.live")}
            {station ? ` · ${formatUpdatedAgo(station.updatedAgoSecs)}` : ""}
          </span>
          <h1>{t("radio.title")}</h1>
          <p>{t(VIBE_DESCS[vibe])}</p>
          <RadioMixBar counts={counts} />
          <div className="radio-bucket-legend compact">
            <span>
              <i className="fav" />
              {t("radio.bucket.favorite")} {counts.favorite}
            </span>
            <span>
              <i className="deep" />
              {t("radio.bucket.deepCut")} {counts.deepCut}
            </span>
            <span>
              <i className="fresh" />
              {t("radio.bucket.newArtist")} {counts.newArtist}
            </span>
            <span>
              <i className="sim" />
              {t("radio.bucket.similar")} {counts.similar}
            </span>
          </div>
          <div className="radio-view-hero-buttons">
            <button
              type="button"
              className="radio-tune-btn"
              disabled={items.length === 0 || loading}
              onClick={() => void handlePlay(0)}
            >
              <Play size={16} fill="currentColor" />
              <span>{t("radio.tuneIn")}</span>
            </button>
            <button
              type="button"
              className="secondary-btn"
              disabled={items.length === 0 || savingPlaylist}
              onClick={() => void handleSavePlaylist()}
            >
              {savingPlaylist ? <Loader2 size={14} className="spin" /> : <ListPlus size={14} />}
              <span>{t("radio.savePlaylist")}</span>
            </button>
          </div>
        </div>
      </section>

      <div className="chip-scroll-row" role="tablist" aria-label={t("radio.title")}>
        {VIBES.map((id) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={vibe === id}
            className="chip"
            onClick={() => setVibe(id)}
          >
            {t(VIBE_LABELS[id])}
          </button>
        ))}
      </div>

      {loading && items.length === 0 ? (
        <div className="radio-loading-state" role="status">
          <Loader2 size={22} className="spin" />
          <span>{t("radio.loading")}</span>
        </div>
      ) : items.length === 0 ? (
        <div className="radio-empty-state">
          <p>{t("radio.empty")}</p>
        </div>
      ) : (
        <div className="radio-track-list">
          {items.map((item, idx) => {
            const key = trackKey(item.track);
            const liked = isTrackLiked(item.track, likedKeys, likedSigs);
            const active =
              player?.currentTrack && trackKey(player.currentTrack) === key;
            return (
              <div
                key={key}
                className="radio-track-row"
                data-active={active || undefined}
                onClick={() => void handlePlay(idx)}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    void handlePlay(idx);
                  }
                }}
              >
                <div className="radio-track-cover-wrap">
                  {item.track.coverUrl ? (
                    <CoverImage
                      size={64}
                      src={item.track.coverUrl}
                      alt=""
                      className="radio-track-cover"
                      loading="lazy"
                    />
                  ) : (
                    <div className="radio-track-cover fallback">
                      <Disc3 size={20} />
                    </div>
                  )}
                </div>
                <div className="radio-track-meta">
                  <strong>{item.track.title}</strong>
                  <span className="radio-track-artist">
                    {item.track.artists.map((a) => a.name).join(", ")}
                  </span>
                  <span className={`radio-reason-badge bucket-${item.bucket}`}>
                    {formatReason(item)}
                  </span>
                </div>
                <div className="radio-track-actions" onClick={(e) => e.stopPropagation()}>
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={liked ? "Unlike" : "Like"}
                    data-liked={liked || undefined}
                    onClick={() => void toggleLike(item.track)}
                  >
                    <Heart size={16} fill={liked ? "currentColor" : "none"} />
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={t("radio.dismiss")}
                    title={t("radio.dismiss")}
                    onClick={() => void handleDismiss(item)}
                  >
                    <X size={16} />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
