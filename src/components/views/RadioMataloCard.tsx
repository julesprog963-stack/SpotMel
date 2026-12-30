import { useEffect, useState } from "react";
import radioAnimUrl from "../../assets/radio/radio-matalo.webp";
import radioPosterUrl from "../../assets/radio/radio-matalo-poster.webp";
import { api } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";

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

function PixelNoteSingle() {
  return (
    <svg viewBox="0 0 8 8" width="18" height="18" shapeRendering="crispEdges" aria-hidden="true">
      <rect x="4" y="1" width="1" height="5" fill="currentColor" />
      <rect x="5" y="1" width="1" height="1" fill="currentColor" />
      <rect x="6" y="2" width="1" height="2" fill="currentColor" />
      <rect x="2" y="5" width="3" height="2" fill="currentColor" />
      <rect x="1" y="6" width="2" height="1" fill="currentColor" />
    </svg>
  );
}

function PixelNoteDouble() {
  return (
    <svg viewBox="0 0 10 9" width="22" height="20" shapeRendering="crispEdges" aria-hidden="true">
      <rect x="3" y="1" width="6" height="1" fill="currentColor" />
      <rect x="3" y="2" width="6" height="1" fill="currentColor" />
      <rect x="3" y="2" width="1" height="5" fill="currentColor" />
      <rect x="8" y="2" width="1" height="4" fill="currentColor" />
      <rect x="1" y="6" width="3" height="2" fill="currentColor" />
      <rect x="6" y="5" width="3" height="2" fill="currentColor" />
    </svg>
  );
}

export function PixelMusicNotes() {
  return (
    <div className="radio-pixel-notes" aria-hidden="true">
      <span className="radio-pixel-note n1">
        <PixelNoteSingle />
      </span>
      <span className="radio-pixel-note n2">
        <PixelNoteDouble />
      </span>
      <span className="radio-pixel-note n3">
        <PixelNoteSingle />
      </span>
      <span className="radio-pixel-note n4">
        <PixelNoteDouble />
      </span>
      <span className="radio-pixel-note n5">
        <PixelNoteSingle />
      </span>
      <span className="radio-pixel-note n6">
        <PixelNoteSingle />
      </span>
    </div>
  );
}

export function RadioMataloCard() {
  const { t } = useT();
  const logoSrc = useRadioLogoSrc();
  const { navigate, player } = useSpotMelStore();

  const isPlayingRadio =
    player?.contextUri === "radio-matalo" &&
    (player.status === "playing" || player.status === "loading");

  // Warm the unified station cache after initial boot so Home feed requests finish first.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void api.getRadioMatalo("mix", false).catch(() => {
        // Non-blocking warm-up
      });
    }, 1200);
    return () => window.clearTimeout(timer);
  }, []);

  return (
    <section className="radio-matalo-home-section">
      <button
        type="button"
        className="radio-matalo-float"
        data-playing={isPlayingRadio || undefined}
        aria-label={t("radio.title")}
        onClick={() => navigate({ page: "radioMatalo" })}
      >
        <div className="radio-matalo-stage">
          {isPlayingRadio && <PixelMusicNotes />}
          <img
            src={logoSrc}
            alt=""
            className="radio-matalo-logo"
            width={287}
            height={225}
            decoding="async"
          />
        </div>
        <span className="radio-matalo-pixel-title">{t("radio.title")}</span>
      </button>
    </section>
  );
}
