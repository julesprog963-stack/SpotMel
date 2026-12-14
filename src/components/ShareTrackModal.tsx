import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Disc3, Share2, X } from "lucide-react";
import { api, formatDuration, trackKey } from "../api";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import type { Track } from "../types";
import { PIXEL_SCENE_ASSETS, type ConcretePixelScene } from "./hardware/PixelArtBackdrop";
import { SpotMelSignature } from "./SplashScreen";

const SHARE_SCENE_CHOICES: ConcretePixelScene[] = [
  "rain",
  "lake",
  "club_laser",
  "beach_sunset",
  "folk_plaza",
  "folk_altar",
  "beach_biolum",
  "club_arcade",
];

const SPOTMEL_LOGO_OUTLINE_PATH =
  "M256 214 151 112v174c-19-7-48-4-65 12-18 17-23 35-11 51 14 20 42 23 65 9 19-11 31-30 31-52V179l85 74 86-74v127c0 22 12 41 31 52 23 14 51 11 65-9 12-16 7-34-11-51-17-16-46-19-66-12V112Z";
const SPOTMEL_LOGO_WAVE_PATH =
  "M194 334c9 4 12-12 18-7 6 5 5 32 14 32 8 0 8-14 8-27v-23m22-18v88m24-70v43c0 6 8 11 13 0 4-10 3-28 9-25 5 4 8 9 17 7";

function pickSeededShareScene(seed: string, activeScene: string): ConcretePixelScene {
  if (activeScene in PIXEL_SCENE_ASSETS) {
    return activeScene as ConcretePixelScene;
  }
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return SHARE_SCENE_CHOICES[Math.abs(h) % SHARE_SCENE_CHOICES.length];
}

function resolveCanonicalShareUrl(track: Track): string {
  if (track.externalUri && track.externalUri.startsWith("https://")) {
    return track.externalUri;
  }
  if (track.provider === "spotify" && track.id) {
    return `https://open.spotify.com/track/${encodeURIComponent(track.id)}`;
  }
  const vid = track.ytVideoId || track.id;
  if (vid && track.provider === "ytmusic") {
    return `https://music.youtube.com/watch?v=${encodeURIComponent(vid)}`;
  }
  return "https://julesprog963-stack.github.io/SpotMel/";
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);
  ctx.lineTo(x + w, y + h - r);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  ctx.lineTo(x + r, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function drawCoverImage(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  dx: number,
  dy: number,
  dw: number,
  dh: number,
) {
  const sw = img.naturalWidth || img.width;
  const sh = img.naturalHeight || img.height;
  if (!sw || !sh) return;
  const scale = Math.max(dw / sw, dh / sh);
  const w = sw * scale;
  const h = sh * scale;
  ctx.drawImage(img, dx + (dw - w) / 2, dy + (dh - h) / 2, w, h);
}

function wrapTextLines(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
  maxLines: number,
): string[] {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [""];
  const lines: string[] = [];
  let current = "";
  for (const word of words) {
    const test = current ? `${current} ${word}` : word;
    if (ctx.measureText(test).width <= maxWidth) {
      current = test;
    } else {
      if (current) lines.push(current);
      current = word;
      if (lines.length >= maxLines) break;
    }
  }
  if (current && lines.length < maxLines) {
    lines.push(current);
  }
  if (lines.length === maxLines && words.join(" ").length > lines.join(" ").length) {
    const last = lines[maxLines - 1];
    lines[maxLines - 1] = last.length > 2 ? `${last.slice(0, -2).trimEnd()}…` : last;
  }
  return lines;
}

function loadImg(src: string, anonymousCors: boolean): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    if (anonymousCors) img.crossOrigin = "anonymous";
    const timer = window.setTimeout(() => resolve(null), 4500);
    img.onload = () => {
      window.clearTimeout(timer);
      resolve(img);
    };
    img.onerror = () => {
      window.clearTimeout(timer);
      resolve(null);
    };
    img.src = src;
  });
}

async function renderShareCardPngBase64(
  track: Track,
  sceneAssetUrl: string,
  shareUrl: string,
  unknownArtistLabel: string,
): Promise<string> {
  const W = 1080;
  const H = 1350;
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas unavailable");

  const [sceneImg, coverImg] = await Promise.all([
    loadImg(sceneAssetUrl, false),
    track.coverUrl ? loadImg(track.coverUrl, true) : Promise.resolve(null),
  ]);

  // Base fallback gradient
  const bg = ctx.createLinearGradient(0, 0, W, H);
  bg.addColorStop(0, "#10182b");
  bg.addColorStop(0.55, "#151d33");
  bg.addColorStop(1, "#080b12");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, W, H);

  // Selected SpotMel Pixel-Art Atmosphere scene background
  if (sceneImg) {
    ctx.save();
    drawCoverImage(ctx, sceneImg, 0, 0, W, H);
    ctx.restore();
  }

  // Atmospheric dark scrim so foreground cover & text stay crisp
  const shade = ctx.createLinearGradient(0, 0, 0, H);
  shade.addColorStop(0, "rgba(6, 9, 16, 0.42)");
  shade.addColorStop(0.45, "rgba(7, 10, 18, 0.56)");
  shade.addColorStop(1, "rgba(5, 7, 12, 0.92)");
  ctx.fillStyle = shade;
  ctx.fillRect(0, 0, W, H);

  // Translucent SpotMel glass card frame
  const cardX = 76;
  const cardY = 80;
  const cardW = W - 152;
  const cardH = H - 160;
  ctx.save();
  drawRoundedRect(ctx, cardX, cardY, cardW, cardH, 46);
  ctx.fillStyle = "rgba(10, 14, 24, 0.56)";
  ctx.fill();
  ctx.lineWidth = 3;
  ctx.strokeStyle = "rgba(255, 255, 255, 0.2)";
  ctx.stroke();
  ctx.restore();

  // Real SpotMel SVG Logo + "SpotMel" brand lockup at top-left
  ctx.save();
  // SpotMelSignature viewBox="52 98 408 296" -> scale to 68px tall
  const logoScale = 64 / 296;
  ctx.translate(cardX + 54 - 52 * logoScale, cardY + 38 - 98 * logoScale);
  ctx.scale(logoScale, logoScale);
  ctx.strokeStyle = "#f8fafc";
  ctx.lineWidth = 22;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.stroke(new Path2D(SPOTMEL_LOGO_OUTLINE_PATH));
  ctx.strokeStyle = "#5eead4";
  ctx.stroke(new Path2D(SPOTMEL_LOGO_WAVE_PATH));
  ctx.restore();

  ctx.fillStyle = "#f8fafc";
  ctx.font = "800 38px system-ui, -apple-system, sans-serif";
  ctx.fillText("SpotMel", cardX + 154, cardY + 84);

  // Cover artwork frame
  const artSize = 684;
  const artX = (W - artSize) / 2;
  const artY = cardY + 144;
  ctx.save();
  ctx.shadowColor = "rgba(0, 0, 0, 0.65)";
  ctx.shadowBlur = 46;
  ctx.shadowOffsetY = 22;
  drawRoundedRect(ctx, artX, artY, artSize, artSize, 34);
  ctx.fillStyle = "#161d2f";
  ctx.fill();
  ctx.restore();

  ctx.save();
  drawRoundedRect(ctx, artX, artY, artSize, artSize, 34);
  ctx.clip();
  if (coverImg) {
    drawCoverImage(ctx, coverImg, artX, artY, artSize, artSize);
  } else {
    const fb = ctx.createLinearGradient(artX, artY, artX + artSize, artY + artSize);
    fb.addColorStop(0, "#26314c");
    fb.addColorStop(1, "#121726");
    ctx.fillStyle = fb;
    ctx.fillRect(artX, artY, artSize, artSize);
    ctx.fillStyle = "rgba(255,255,255,0.22)";
    ctx.beginPath();
    ctx.arc(W / 2, artY + artSize / 2, 110, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();

  // Title + artist + album
  const textX = cardX + 60;
  const textMaxW = cardW - 120;
  let cursorY = artY + artSize + 76;

  ctx.fillStyle = "#f8fafc";
  ctx.font = "800 48px system-ui, -apple-system, sans-serif";
  const titleLines = wrapTextLines(ctx, track.title, textMaxW, 2);
  for (const line of titleLines) {
    ctx.fillText(line, textX, cursorY);
    cursorY += 58;
  }

  const artistStr = track.artists.map((a) => a.name).join(", ") || unknownArtistLabel;
  ctx.fillStyle = "rgba(226, 232, 240, 0.88)";
  ctx.font = "600 34px system-ui, -apple-system, sans-serif";
  ctx.fillText(wrapTextLines(ctx, artistStr, textMaxW, 1)[0], textX, cursorY + 6);
  cursorY += 50;

  const metaParts: string[] = [];
  if (track.album?.name) metaParts.push(track.album.name);
  if (track.durationMs > 0) metaParts.push(formatDuration(track.durationMs));
  if (metaParts.length > 0) {
    ctx.fillStyle = "rgba(186, 200, 220, 0.86)";
    ctx.font = "500 26px system-ui, -apple-system, sans-serif";
    ctx.fillText(wrapTextLines(ctx, metaParts.join(" · "), textMaxW, 1)[0], textX, cursorY + 4);
  }

  // Bottom hairline + clean URL
  const footY = cardY + cardH - 48;
  ctx.strokeStyle = "rgba(255, 255, 255, 0.14)";
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(textX, footY - 42);
  ctx.lineTo(cardX + cardW - 60, footY - 42);
  ctx.stroke();

  const shortHost = shareUrl.replace(/^https?:\/\//, "").split("?")[0];
  ctx.fillStyle = "rgba(255, 255, 255, 0.62)";
  ctx.font = "500 22px monospace";
  ctx.fillText(wrapTextLines(ctx, shortHost, textMaxW, 1)[0], textX, footY);

  const dataUrl = canvas.toDataURL("image/png");
  return dataUrl.split(",")[1] ?? "";
}

export function ShareTrackModal() {
  const { t } = useT();
  const { shareTrack, setShareTrack, pixelScene, showToast } = useSpotMelStore();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [busyShare, setBusyShare] = useState(false);
  const [copied, setCopied] = useState(false);
  const [resolvedSpotifyUrl, setResolvedSpotifyUrl] = useState<string | null>(null);
  const [selectedScene, setSelectedScene] = useState<ConcretePixelScene>("rain");

  const activeTrackKey = shareTrack ? trackKey(shareTrack) : "";

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (shareTrack && !dlg.open) {
      setCopied(false);
      setResolvedSpotifyUrl(null);
      setSelectedScene(pickSeededShareScene(trackKey(shareTrack) + shareTrack.title, pixelScene));
      dlg.showModal();
    } else if (!shareTrack && dlg.open) {
      dlg.close();
    }
  }, [shareTrack, pixelScene]);

  useEffect(() => {
    if (!shareTrack || shareTrack.provider === "spotify") return;
    let cancelled = false;
    void api
      .resolveSpotifyShareUrl(shareTrack)
      .then((url) => {
        if (!cancelled && url.includes("open.spotify.com/track/")) {
          setResolvedSpotifyUrl(url);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [activeTrackKey, shareTrack]);

  const shareUrl = useMemo(() => {
    if (!shareTrack) return "";
    return resolvedSpotifyUrl || resolveCanonicalShareUrl(shareTrack);
  }, [shareTrack, resolvedSpotifyUrl]);

  if (!shareTrack) {
    return (
      <dialog
        ref={dialogRef}
        className="spotmel-dialog share-track-dialog"
        onCancel={(e) => {
          e.preventDefault();
          setShareTrack(null);
        }}
      />
    );
  }

  const sceneAssetUrl = PIXEL_SCENE_ASSETS[selectedScene] ?? PIXEL_SCENE_ASSETS.rain;
  const artistNames =
    shareTrack.artists.map((a) => a.name).join(", ") || t("home.artistFallback");
  const shareText = `${shareTrack.title} — ${artistNames}\n${shareUrl}`;

  const handleCopyLink = async () => {
    try {
      await navigator.clipboard.writeText(shareUrl);
      setCopied(true);
      showToast(t("share.copiedToast"));
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      showToast(t("share.copyErr"));
    }
  };

  const handleShare = async () => {
    if (busyShare) return;
    setBusyShare(true);
    try {
      let pngBase64: string | null = null;
      try {
        pngBase64 = await renderShareCardPngBase64(
          shareTrack,
          sceneAssetUrl,
          shareUrl,
          t("home.artistFallback"),
        );
      } catch {
        pngBase64 = null;
      }

      const handledNative = await api.shareTrackNative(shareTrack.title, shareText, pngBase64);
      if (handledNative) {
        setShareTrack(null);
        return;
      }
      if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
        await navigator.share({
          title: `${shareTrack.title} — ${artistNames}`,
          text: `${shareTrack.title} — ${artistNames}`,
          url: shareUrl,
        });
        setShareTrack(null);
        return;
      }
      await handleCopyLink();
    } catch {
      // User dismissed share sheet
    } finally {
      setBusyShare(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="spotmel-dialog share-track-dialog"
      onCancel={(e) => {
        e.preventDefault();
        setShareTrack(null);
      }}
      onClick={(e) => {
        if (e.target === dialogRef.current) setShareTrack(null);
      }}
    >
      <div className="dialog-header">
        <div>
          <h3>
            <Share2 size={17} /> {t("share.modalTitle")}
          </h3>
          <p className="muted-text">{t("share.modalSubtitle")}</p>
        </div>
        <button
          type="button"
          className="icon-btn-sm"
          aria-label={t("app.nav.close")}
          onClick={() => setShareTrack(null)}
        >
          <X size={16} />
        </button>
      </div>

      <div className="share-card-preview">
        <img src={sceneAssetUrl} alt="" className="share-card-bg" aria-hidden="true" />
        <div className="share-card-scrim" aria-hidden="true" />
        <div className="share-card-top">
          <div className="share-card-brand">
            <SpotMelSignature className="share-card-sig" />
            <span>SpotMel</span>
          </div>
        </div>
        <div className="share-card-art-wrap">
          {shareTrack.coverUrl ? (
            <img src={shareTrack.coverUrl} alt={shareTrack.title} className="share-card-art" />
          ) : (
            <div className="share-card-art fallback">
              <Disc3 size={48} />
            </div>
          )}
        </div>
        <div className="share-card-meta">
          <strong>{shareTrack.title}</strong>
          <span>{artistNames}</span>
          {(shareTrack.album?.name || shareTrack.durationMs > 0) && (
            <small>
              {[
                shareTrack.album?.name,
                shareTrack.durationMs > 0 ? formatDuration(shareTrack.durationMs) : null,
              ]
                .filter(Boolean)
                .join(" · ")}
            </small>
          )}
        </div>
      </div>

      <div className="share-scene-strip" role="listbox" aria-label={t("share.bgLabel")}>
        {SHARE_SCENE_CHOICES.map((sc) => (
          <button
            key={sc}
            type="button"
            role="option"
            aria-selected={selectedScene === sc}
            className="share-scene-thumb"
            data-selected={selectedScene === sc}
            onClick={() => setSelectedScene(sc)}
          >
            <img src={PIXEL_SCENE_ASSETS[sc]} alt="" loading="lazy" />
          </button>
        ))}
      </div>

      <div className="share-actions-row share-actions-two">
        <button
          type="button"
          className="primary-btn"
          disabled={busyShare}
          onClick={() => void handleShare()}
        >
          <Share2 size={16} /> {busyShare ? t("share.renderingCard") : t("share.shareBtn")}
        </button>
        <button type="button" className="secondary-btn" onClick={() => void handleCopyLink()}>
          {copied ? <Check size={16} /> : <Copy size={16} />}
          {copied ? t("share.copiedShort") : t("share.copyLinkBtn")}
        </button>
      </div>
    </dialog>
  );
}
