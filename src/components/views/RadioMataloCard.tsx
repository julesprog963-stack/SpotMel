import { useEffect, useState } from "react";
import { Loader2, Play, Radio } from "lucide-react";
import radioAnimUrl from "../../assets/radio/radio-matalo.webp";
import radioPosterUrl from "../../assets/radio/radio-matalo-poster.webp";
import { api } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { RadioMataloCounts, RadioMataloStation } from "../../types";

export function useRadioLogoSrc(): string {
  const [staticMode, setStaticMode] = useState<boolean>(() => {
    if (typeof document === "undefined" || typeof window === "undefined") return false;
    const lowSpec = document.documentElement.getAttribute("data-low-spec") === "true";
    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    return lowSpec || reduced;
  });

  useEffect(() => {
    if (typeof document === "undefined" || typeof window === "undefined") return;
    const mq = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const update = () => {
      const lowSpec = document.documentElement.getAttribute("data-low-spec") === "true";
      setStaticMode(lowSpec || (mq?.matches ?? false));
    };
    const obs = new MutationObserver(update);
    obs.observe(document.documentElement, { attributes: true, attributeFilter: ["data-low-spec"] });
    mq?.addEventListener?.("change", update);
    return () => {
      obs.disconnect();
      mq?.removeEventListener?.("change", update);
    };
  }, []);

  return staticMode ? radioPosterUrl : radioAnimUrl;
}

export function RadioMixBar({ counts }: { counts: RadioMataloCounts }) {
  const total = Math.max(
    1,
    counts.favorite + counts.deepCut + counts.newArtist + counts.similar,
  );
  return (
    <div className="radio-mix-bar" aria-hidden="true">
      {counts.favorite > 0 && (
        <span
          className="radio-mix-seg fav"
          style={{ width: `${(counts.favorite / total) * 100}%` }}
        />
      )}
      {counts.deepCut > 0 && (
        <span
          className="radio-mix-seg deep"
          style={{ width: `${(counts.deepCut / total) * 100}%` }}
        />
      )}
      {counts.newArtist > 0 && (
        <span
          className="radio-mix-seg fresh"
          style={{ width: `${(counts.newArtist / total) * 100}%` }}
        />
      )}
      {counts.similar > 0 && (
        <span
          className="radio-mix-seg sim"
          style={{ width: `${(counts.similar / total) * 100}%` }}
        />
      )}
    </div>
  );
}

export function RadioMataloCard() {
  const { t } = useT();
  const logoSrc = useRadioLogoSrc();
  const { navigate, setPlayerState, showToast, player, networkOffline, settings } =
    useSpotMelStore();
  const [station, setStation] = useState<RadioMataloStation | null>(null);
  const [tuning, setTuning] = useState(false);

  const isOffline = networkOffline || Boolean(settings?.offlineMode);
  const isPlayingRadio =
    player?.contextUri === "radio-matalo" &&
    (player.status === "playing" || player.status === "loading");

  useEffect(() => {
    let cancelled = false;
    api
      .getRadioMatalo("mix", false)
      .then((res) => {
        if (!cancelled) setStation(res);
      })
      .catch(() => {
        // Keep hero card usable even if offline or first boot fails
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleTuneIn = async () => {
    if (tuning) return;
    setTuning(true);
    try {
      const target =
        station && station.items.length > 0
          ? station
          : await api.getRadioMatalo("mix", !isOffline);
      setStation(target);
      if (target.items.length === 0) {
        showToast(t("radio.empty"));
        return;
      }
      const nextState = await api.playContext(
        target.items.map((it) => it.track),
        0,
        t("radio.title"),
        "radio-matalo",
      );
      setPlayerState(nextState);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setTuning(false);
    }
  };

  const counts = station?.counts ?? {
    favorite: 20,
    deepCut: 25,
    newArtist: 35,
    similar: 20,
  };

  return (
    <section className="shelf-section radio-matalo-home-section">
      <div className="radio-matalo-section-head">
        <h2>
          <span>{t("radio.title")}</span>
          <span className="radio-live-pill" data-offline={isOffline || undefined}>
            <i className="radio-live-dot" aria-hidden="true" />
            {isOffline ? t("radio.offline") : t("radio.live")}
          </span>
        </h2>
        <button
          type="button"
          className="radio-see-all-btn"
          onClick={() => navigate({ page: "radioMatalo" })}
        >
          {t("radio.seeList")}
        </button>
      </div>

      <div
        role="button"
        tabIndex={0}
        className="radio-matalo-hero"
        onClick={() => navigate({ page: "radioMatalo" })}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            navigate({ page: "radioMatalo" });
          }
        }}
      >
        <div className="radio-matalo-glow" aria-hidden="true" />

        <div className="radio-matalo-stage">
          <img
            src={logoSrc}
            alt={t("radio.title")}
            className="radio-matalo-logo"
            width={287}
            height={225}
            decoding="async"
          />
        </div>

        <div className="radio-matalo-body">
          <div className="radio-matalo-copy">
            <strong>{t("radio.cardSubtitle")}</strong>
            <span>
              {station && station.items.length > 0
                ? `${t("radio.tracksCount", { count: station.items.length })} · ${t("radio.cardMeta")}`
                : t("radio.cardMeta")}
            </span>
          </div>

          <RadioMixBar counts={counts} />

          <div className="radio-matalo-footer">
            <div className="radio-bucket-legend" aria-hidden="true">
              <span>
                <i className="fav" />
                {t("radio.bucket.favorite")}
              </span>
              <span>
                <i className="deep" />
                {t("radio.bucket.deepCut")}
              </span>
              <span>
                <i className="fresh" />
                {t("radio.bucket.newArtist")}
              </span>
              <span>
                <i className="sim" />
                {t("radio.bucket.similar")}
              </span>
            </div>

            <button
              type="button"
              className="radio-tune-btn"
              disabled={tuning}
              onClick={(e) => {
                e.stopPropagation();
                void handleTuneIn();
              }}
            >
              {tuning ? (
                <Loader2 size={15} className="spin" />
              ) : isPlayingRadio ? (
                <Radio size={15} />
              ) : (
                <Play size={15} fill="currentColor" />
              )}
              <span>{isPlayingRadio ? t("radio.playingNow") : t("radio.tuneIn")}</span>
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
