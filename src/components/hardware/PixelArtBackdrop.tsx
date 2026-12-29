import { useEffect, useRef, useState, type CSSProperties } from "react";
import lakeImg from "../../assets/scenes/lake.webp";
import rainImg from "../../assets/scenes/rain.webp";
import mountainsImg from "../../assets/scenes/mountains.webp";
import stationImg from "../../assets/scenes/station.webp";
import lighthouseImg from "../../assets/scenes/lighthouse.webp";
import rooftopImg from "../../assets/scenes/rooftop.webp";

import clubLaserImg from "../../assets/scenes/club_laser.webp";
import clubDjImg from "../../assets/scenes/club_dj.webp";
import clubBarImg from "../../assets/scenes/club_bar.webp";
import clubRooftopImg from "../../assets/scenes/club_rooftop.webp";
import clubArcadeImg from "../../assets/scenes/club_arcade.webp";
import clubAlleyImg from "../../assets/scenes/club_alley.webp";

import beachSunsetImg from "../../assets/scenes/beach_sunset.webp";
import beachBonfireImg from "../../assets/scenes/beach_bonfire.webp";
import beachPierImg from "../../assets/scenes/beach_pier.webp";
import beachPalapaImg from "../../assets/scenes/beach_palapa.webp";
import beachBiolumImg from "../../assets/scenes/beach_biolum.webp";
import beachBoardwalkImg from "../../assets/scenes/beach_boardwalk.webp";

import folkPlazaImg from "../../assets/scenes/folk_plaza.webp";
import folkAltarImg from "../../assets/scenes/folk_altar.webp";
import folkCallejonImg from "../../assets/scenes/folk_callejon.webp";
import folkTrajineraImg from "../../assets/scenes/folk_trajinera.webp";
import folkHaciendaImg from "../../assets/scenes/folk_hacienda.webp";
import folkFeriaImg from "../../assets/scenes/folk_feria.webp";

import {
  useSpotMelStore,
  type PixelSceneId,
  type PixelSceneThemeId,
} from "../../store/useSpotMelStore";

export type BuiltInPixelScene = Exclude<
  PixelSceneId,
  "auto" | `custom:${string}` | `custom-screen:${string}` | `custom-slide:${string}`
>;
export type ConcretePixelScene = BuiltInPixelScene;

export const PIXEL_SCENE_ASSETS: Record<BuiltInPixelScene, string> = {
  lake: lakeImg,
  rain: rainImg,
  mountains: mountainsImg,
  station: stationImg,
  lighthouse: lighthouseImg,
  rooftop: rooftopImg,
  club_laser: clubLaserImg,
  club_dj: clubDjImg,
  club_bar: clubBarImg,
  club_rooftop: clubRooftopImg,
  club_arcade: clubArcadeImg,
  club_alley: clubAlleyImg,
  beach_sunset: beachSunsetImg,
  beach_bonfire: beachBonfireImg,
  beach_pier: beachPierImg,
  beach_palapa: beachPalapaImg,
  beach_biolum: beachBiolumImg,
  beach_boardwalk: beachBoardwalkImg,
  folk_plaza: folkPlazaImg,
  folk_altar: folkAltarImg,
  folk_callejon: folkCallejonImg,
  folk_trajinera: folkTrajineraImg,
  folk_hacienda: folkHaciendaImg,
  folk_feria: folkFeriaImg,
};

export const PIXEL_SCENE_VIDEOS: Record<BuiltInPixelScene, string> = {
  lake: "/scenes/lake.mp4",
  rain: "/scenes/rain.mp4",
  mountains: "/scenes/mountains.mp4",
  station: "/scenes/station.mp4",
  lighthouse: "/scenes/lighthouse.mp4",
  rooftop: "/scenes/rooftop.mp4",
  club_laser: "/scenes/club_laser.mp4",
  club_dj: "/scenes/club_dj.mp4",
  club_bar: "/scenes/club_bar.mp4",
  club_rooftop: "/scenes/club_rooftop.mp4",
  club_arcade: "/scenes/club_arcade.mp4",
  club_alley: "/scenes/club_alley.mp4",
  beach_sunset: "/scenes/beach_sunset.mp4",
  beach_bonfire: "/scenes/beach_bonfire.mp4",
  beach_pier: "/scenes/beach_pier.mp4",
  beach_palapa: "/scenes/beach_palapa.mp4",
  beach_biolum: "/scenes/beach_biolum.mp4",
  beach_boardwalk: "/scenes/beach_boardwalk.mp4",
  folk_plaza: "/scenes/folk_plaza.mp4",
  folk_altar: "/scenes/folk_altar.mp4",
  folk_callejon: "/scenes/folk_callejon.mp4",
  folk_trajinera: "/scenes/folk_trajinera.mp4",
  folk_hacienda: "/scenes/folk_hacienda.mp4",
  folk_feria: "/scenes/folk_feria.mp4",
};

export function shouldAnimateBackdrop(opts: {
  preview: boolean;
  isCustom: boolean;
  opacity: number;
  lowSpec: boolean;
  reducedMotion: boolean;
}): boolean {
  return (
    !opts.preview &&
    !opts.isCustom &&
    opts.opacity > 0 &&
    !opts.lowSpec &&
    !opts.reducedMotion
  );
}

function useStaticOnlyBackdrop(): boolean {
  const [staticOnly, setStaticOnly] = useState<boolean>(() => {
    if (typeof document === "undefined" || typeof window === "undefined") {
      return true;
    }
    const lowSpec = document.documentElement.dataset.lowSpec === "true";
    const reduced =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
    return lowSpec || reduced;
  });

  useEffect(() => {
    if (typeof document === "undefined" || typeof window === "undefined") return;
    const mq = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const sync = () => {
      const lowSpec = document.documentElement.dataset.lowSpec === "true";
      const reduced = mq?.matches ?? false;
      setStaticOnly(lowSpec || reduced);
    };
    sync();
    mq?.addEventListener?.("change", sync);
    const obs =
      typeof MutationObserver !== "undefined"
        ? new MutationObserver(sync)
        : null;
    obs?.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-low-spec"],
    });
    return () => {
      mq?.removeEventListener?.("change", sync);
      obs?.disconnect();
    };
  }, []);

  return staticOnly;
}

const THEME_POOLS: Record<Exclude<PixelSceneThemeId, "custom">, BuiltInPixelScene[]> = {
  nocturno: ["lake", "rain", "station", "lighthouse", "mountains", "rooftop"],
  antros: ["club_laser", "club_dj", "club_bar", "club_rooftop", "club_arcade", "club_alley"],
  playero: ["beach_sunset", "beach_biolum", "beach_pier", "beach_bonfire", "beach_palapa", "beach_boardwalk"],
  folkloriko: ["folk_plaza", "folk_callejon", "folk_trajinera", "folk_altar", "folk_hacienda", "folk_feria"],
};

const PAGE_SLOTS: Record<string, number> = {
  home: 0,
  search: 1,
  library: 2,
  liked: 3,
  playlist: 4,
  album: 4,
  artist: 5,
  lyrics: 5,
  player: 5,
};

export function resolveSceneForPage(
  selected: PixelSceneId,
  page?: string,
  theme: PixelSceneThemeId = "nocturno",
): BuiltInPixelScene {
  if (
    selected !== "auto" &&
    !selected.startsWith("custom:") &&
    !selected.startsWith("custom-screen:") &&
    !selected.startsWith("custom-slide:") &&
    selected in PIXEL_SCENE_ASSETS
  ) {
    return selected as BuiltInPixelScene;
  }
  const builtInTheme = theme === "custom" ? "nocturno" : theme;
  const pool = THEME_POOLS[builtInTheme] ?? THEME_POOLS.nocturno;
  const idx = PAGE_SLOTS[page ?? "home"] ?? 0;
  return pool[idx % pool.length];
}

interface LayerSnapshot {
  key: string;
  src: string;
  isCustom: boolean;
}

interface PixelArtBackdropProps {
  scene: PixelSceneId;
  theme?: PixelSceneThemeId;
  pageContext?: string;
  opacity?: number;
  customSrc?: string;
  className?: string;
  preview?: boolean;
}

export function PixelArtBackdrop({
  scene,
  theme = "nocturno",
  pageContext,
  opacity = 55,
  customSrc,
  className = "",
  preview = false,
}: PixelArtBackdropProps) {
  const customBackgrounds = useSpotMelStore((s) => s.customBackgrounds);
  const activeCustomGroupId = useSpotMelStore((s) => s.activeCustomGroupId);
  const customSlideIntervalSec = useSpotMelStore((s) => s.customSlideIntervalSec);

  const slideGroupId = scene.startsWith("custom-slide:")
    ? scene.slice("custom-slide:".length)
    : null;
  const slideGroupItems = slideGroupId
    ? customBackgrounds.filter((b) => b.groupId === slideGroupId)
    : [];
  const slideCount = slideGroupItems.length;

  const [slideIndex, setSlideIndex] = useState(0);

  useEffect(() => {
    setSlideIndex(0);
  }, [slideGroupId, slideCount]);

  useEffect(() => {
    if (preview || !slideGroupId || slideCount <= 1) return;
    const ms = Math.max(5, customSlideIntervalSec) * 1000;
    const timer = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      setSlideIndex((prev) => (prev + 1) % slideCount);
    }, ms);
    return () => window.clearInterval(timer);
  }, [preview, slideGroupId, slideCount, customSlideIntervalSec]);

  let resolvedCustomUrl = customSrc;
  let activeKey = "";

  if (!resolvedCustomUrl && scene.startsWith("custom:")) {
    const targetId = scene.slice("custom:".length);
    const match = customBackgrounds.find((b) => b.id === targetId);
    if (match) {
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && scene.startsWith("custom-screen:")) {
    const groupId = scene.slice("custom-screen:".length);
    const groupItems = customBackgrounds.filter((b) => b.groupId === groupId);
    if (groupItems.length > 0) {
      const idx = PAGE_SLOTS[pageContext ?? "home"] ?? 0;
      const match = groupItems[idx % groupItems.length];
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && slideGroupId && slideCount > 0) {
    const match = slideGroupItems[slideIndex % slideCount];
    if (match) {
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  } else if (!resolvedCustomUrl && scene === "auto" && theme === "custom") {
    const groupItems = customBackgrounds.filter((b) => b.groupId === activeCustomGroupId);
    const pool = groupItems.length > 0 ? groupItems : customBackgrounds;
    if (pool.length > 0) {
      const idx = PAGE_SLOTS[pageContext ?? "home"] ?? 0;
      const match = pool[idx % pool.length];
      resolvedCustomUrl = match.url;
      activeKey = `custom:${match.id}`;
    }
  }

  const fallbackBuiltIn = resolveSceneForPage(scene, pageContext, theme);
  const isCustom = Boolean(resolvedCustomUrl);
  const src = resolvedCustomUrl ?? PIXEL_SCENE_ASSETS[fallbackBuiltIn];
  if (!activeKey) {
    activeKey = isCustom ? `custom-preview-${src}` : fallbackBuiltIn;
  }
  const activeScene = isCustom ? "custom" : fallbackBuiltIn;
  const staticOnly = useStaticOnlyBackdrop();
  const [readyVideoKey, setReadyVideoKey] = useState<string | null>(null);
  const [failedVideoKey, setFailedVideoKey] = useState<string | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);

  const canPlayVideo =
    shouldAnimateBackdrop({
      preview,
      isCustom,
      opacity,
      lowSpec: staticOnly,
      reducedMotion: false,
    }) && failedVideoKey !== fallbackBuiltIn;
  const videoSrc = canPlayVideo ? PIXEL_SCENE_VIDEOS[fallbackBuiltIn] : null;
  const isVideoReady = canPlayVideo && readyVideoKey === fallbackBuiltIn;

  useEffect(() => {
    if (!canPlayVideo || !videoSrc) return;
    const vid = videoRef.current;
    if (!vid) return;

    const syncPlayback = () => {
      if (typeof document !== "undefined" && document.hidden) {
        vid.pause();
      } else {
        void vid.play().catch(() => {});
      }
    };
    syncPlayback();
    document.addEventListener("visibilitychange", syncPlayback);
    return () => {
      document.removeEventListener("visibilitychange", syncPlayback);
      vid.pause();
    };
  }, [canPlayVideo, videoSrc]);

  // Double-buffered A/B crossfade slots inside a single opacity-controlled stage
  // so combined opacity never spikes or drops when transitioning between photos.
  const [slots, setSlots] = useState<[LayerSnapshot | null, LayerSnapshot | null]>(() => [
    { key: activeKey, src, isCustom },
    null,
  ]);
  const [activeSlot, setActiveSlot] = useState<0 | 1>(0);
  const activeSlotRef = useRef<0 | 1>(0);
  const currentKeyRef = useRef<string>(activeKey);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    if (preview) {
      currentKeyRef.current = activeKey;
      activeSlotRef.current = 0;
      setActiveSlot(0);
      setSlots([{ key: activeKey, src, isCustom }, null]);
      return;
    }

    if (currentKeyRef.current === activeKey) return;
    currentKeyRef.current = activeKey;

    let cancelled = false;
    const nextLayer: LayerSnapshot = { key: activeKey, src, isCustom };

    const commitSwap = () => {
      if (cancelled) return;
      const nextSlot: 0 | 1 = activeSlotRef.current === 0 ? 1 : 0;
      setSlots((prev) =>
        nextSlot === 0 ? [nextLayer, prev[1]] : [prev[0], nextLayer],
      );
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
      }
      // Stage nextSlot at opacity 0 first, then activate on next frame for smooth CSS crossfade
      rafRef.current = requestAnimationFrame(() => {
        rafRef.current = requestAnimationFrame(() => {
          if (cancelled) return;
          activeSlotRef.current = nextSlot;
          setActiveSlot(nextSlot);
        });
      });
    };

    const preloader = new Image();
    preloader.src = src;
    if (typeof preloader.decode === "function") {
      preloader.decode().then(commitSwap).catch(commitSwap);
    } else if (preloader.complete) {
      commitSwap();
    } else {
      preloader.onload = commitSwap;
      preloader.onerror = commitSwap;
    }

    return () => {
      cancelled = true;
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, [activeKey, src, isCustom, preview]);

  const pct = Math.max(0, Math.min(100, opacity)) / 100;
  const imgOpacity = preview ? Math.max(0.45, pct) : pct;
  const maskTop = preview ? 0.14 : (0.75 * (1 - pct)).toFixed(3);
  const maskMid = preview ? 0.42 : (0.16 + 0.72 * (1 - pct)).toFixed(3);
  const maskBot = preview ? 0.72 : (0.38 + 0.62 * (1 - pct)).toFixed(3);

  return (
    <div
      className={`pixel-backdrop ${className}`}
      data-scene={activeScene}
      data-custom={isCustom ? "true" : undefined}
      data-video={isVideoReady ? "true" : undefined}
      data-preview={preview}
      aria-hidden="true"
    >
      {preview ? (
        <img
          src={src}
          alt=""
          className="pixel-backdrop-img"
          data-custom={isCustom ? "true" : undefined}
          style={{ opacity: imgOpacity }}
        />
      ) : (
        <div
          className="pixel-backdrop-stage"
          style={{ opacity: imgOpacity } as CSSProperties}
        >
          {slots.map((layer, idx) =>
            layer ? (
              <img
                key={idx}
                src={layer.src}
                alt=""
                className="pixel-backdrop-img pixel-backdrop-layer"
                data-custom={layer.isCustom ? "true" : undefined}
                data-active={activeSlot === idx ? "true" : "false"}
              />
            ) : null,
          )}
          {videoSrc && (
            <video
              key={fallbackBuiltIn}
              ref={videoRef}
              src={videoSrc}
              poster={PIXEL_SCENE_ASSETS[fallbackBuiltIn]}
              className="pixel-backdrop-video"
              data-ready={isVideoReady ? "true" : "false"}
              muted
              loop
              playsInline
              autoPlay
              preload="auto"
              disablePictureInPicture
              disableRemotePlayback
              onLoadedData={() => setReadyVideoKey(fallbackBuiltIn)}
              onPlaying={() => setReadyVideoKey(fallbackBuiltIn)}
              onError={() => setFailedVideoKey(fallbackBuiltIn)}
              onEnded={(e) => {
                e.currentTarget.currentTime = 0;
                void e.currentTarget.play().catch(() => {});
              }}
            />
          )}
        </div>
      )}
      {!preview &&
        !isCustom &&
        !isVideoReady &&
        (activeScene === "rain" || activeScene === "club_alley") && (
          <div className="pixel-ambient-rain" />
        )}
      {!preview &&
        !isCustom &&
        !isVideoReady &&
        (activeScene === "lake" ||
          activeScene === "mountains" ||
          activeScene === "lighthouse" ||
          activeScene === "beach_biolum" ||
          activeScene === "beach_pier" ||
          activeScene === "beach_boardwalk" ||
          activeScene === "folk_trajinera") && <div className="pixel-ambient-mist" />}
      <div
        className="pixel-backdrop-mask"
        style={{
          background: `linear-gradient(180deg, rgba(8, 9, 12, ${maskTop}) 0%, rgba(8, 9, 12, ${maskMid}) 46%, rgba(8, 9, 12, ${maskBot}) 82%, rgba(8, 9, 12, ${preview ? 0.85 : Math.min(0.96, Number(maskBot) + 0.18)}) 100%)`,
        }}
      />
    </div>
  );
}
