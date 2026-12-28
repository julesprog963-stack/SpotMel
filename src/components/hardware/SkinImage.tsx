import { useEffect, useRef, type ImgHTMLAttributes } from "react";

type Props = ImgHTMLAttributes<HTMLImageElement> & {
  src: string;
  /** Defer heavy offscreen resampling so hidden layers do not contend with slide-up transitions. */
  defer?: boolean;
};

// Persist resampled blob URLs across opens so reopening a chassis from minimized never stutters or flashes blank.
const resampledCache = new Map<string, string>();
const MAX_CACHE_ENTRIES = 24;

function rememberResampled(key: string, url: string) {
  if (resampledCache.has(key)) {
    resampledCache.delete(key);
  } else if (resampledCache.size >= MAX_CACHE_ENTRIES) {
    const oldestKey = resampledCache.keys().next().value;
    if (oldestKey) {
      const oldestUrl = resampledCache.get(oldestKey);
      if (oldestUrl) URL.revokeObjectURL(oldestUrl);
      resampledCache.delete(oldestKey);
    }
  }
  resampledCache.set(key, url);
}

// Enhance local detail once at source resolution. Skip the transparent outline
// and clamp the correction to avoid halos around lettering and chrome.
function sharpen(source: HTMLImageElement) {
  const canvas = document.createElement("canvas");
  const width = canvas.width = source.naturalWidth;
  const height = canvas.height = source.naturalHeight;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return source;
  context.drawImage(source, 0, 0);
  const frame = context.getImageData(0, 0, width, height);
  const pixels = frame.data;
  const input = pixels.slice();
  const stride = width * 4;
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const start = y * stride + x * 4;
      if (input[start + 3] < 255) continue;
      for (let i = start; i < start + 3; i++) {
        const neighbors = input[i-4] + input[i+4] + input[i-stride] + input[i+stride];
        const correction = (4 * input[i] - neighbors) * 0.22;
        pixels[i] += Math.min(14, Math.max(-14, correction));
      }
    }
  }
  context.putImageData(frame, 0, 0);
  return canvas;
}

// Keep the native image for fast first paint, small previews and older WebViews.
// Only the displayed skin needs a high-quality resample at physical pixel size.
export function SkinImage({ src, defer = false, ...props }: Props) {
  const image = useRef<HTMLImageElement>(null);

  useEffect(() => {
    const element = image.current;
    if (!element) return;
    if (document.documentElement.dataset.lowSpec === "true") return;
    if (!window.createImageBitmap || !window.ResizeObserver) return;

    let generation = 0;
    let lastWidth = 0;
    let deferTimer: number | null = null;
    const original = new Image();
    original.src = src;

    async function applyDecoded(target: HTMLImageElement, url: string, reqId: number) {
      if (target.src === url) return;
      const pre = new Image();
      pre.src = url;
      await pre.decode();
      if (reqId !== generation) return;
      target.src = url;
    }

    async function render(width: number) {
      if (!element || width <= 0 || width === lastWidth) return;
      lastWidth = width;
      const request = ++generation;
      const cacheKey = `${src}::${width}`;
      const hit = resampledCache.get(cacheKey);
      if (hit) {
        await applyDecoded(element, hit, request);
        return;
      }
      await original.decode();
      if (request !== generation || width <= original.naturalWidth) return;
      const height = Math.round(width * original.naturalHeight / original.naturalWidth);
      const bitmap = await createImageBitmap(sharpen(original), {
        resizeWidth: width, resizeHeight: height, resizeQuality: "high",
      });
      if (request !== generation) {
        bitmap.close();
        return;
      }
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d");
      context?.drawImage(bitmap, 0, 0);
      bitmap.close();
      if (!context) return;
      canvas.toBlob(blob => {
        if (!blob || request !== generation) return;
        const url = URL.createObjectURL(blob);
        rememberResampled(cacheKey, url);
        void applyDecoded(element, url, request).catch(() => {});
      }, "image/png");
    }

    const observer = new ResizeObserver(([entry]) => {
      const width = Math.min(1440, Math.round(entry.contentRect.width * window.devicePixelRatio));
      // Local asset decoding may be unavailable under a restrictive WebView.
      const hit = resampledCache.get(`${src}::${width}`);
      if (hit || !defer) {
        void render(width).catch(() => {});
        return;
      }
      if (deferTimer !== null) window.clearTimeout(deferTimer);
      deferTimer = window.setTimeout(() => {
        deferTimer = null;
        void render(width).catch(() => {});
      }, 360);
    });
    observer.observe(element);
    return () => {
      generation++;
      if (deferTimer !== null) window.clearTimeout(deferTimer);
      observer.disconnect();
    };
  }, [src, defer]);

  return <img key={src} ref={image} src={src} decoding="sync" {...props} />;
}
