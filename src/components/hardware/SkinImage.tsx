import { useEffect, useRef, type ImgHTMLAttributes } from "react";

type Props = ImgHTMLAttributes<HTMLImageElement> & { src: string };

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
export function SkinImage({ src, ...props }: Props) {
  const image = useRef<HTMLImageElement>(null);

  useEffect(() => {
    const element = image.current;
    if (!element || !window.createImageBitmap || !window.ResizeObserver) return;
    let generation = 0;
    let lastWidth = 0;
    let objectUrl: string | undefined;
    const original = new Image();
    original.src = src;

    async function render(width: number) {
      if (!element || width <= 0 || width === lastWidth) return;
      lastWidth = width;
      const request = ++generation;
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
        if (objectUrl) URL.revokeObjectURL(objectUrl);
        objectUrl = URL.createObjectURL(blob);
        element.src = objectUrl;
      }, "image/png");
    }

    const observer = new ResizeObserver(([entry]) => {
      const width = Math.min(1440, Math.round(entry.contentRect.width * window.devicePixelRatio));
      // Local asset decoding may be unavailable under a restrictive WebView.
      void render(width).catch(() => {});
    });
    observer.observe(element);
    return () => {
      generation++;
      observer.disconnect();
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [src]);

  return <img key={src} ref={image} src={src} {...props} />;
}
