import { useState, type ImgHTMLAttributes } from "react";

interface CoverProps extends ImgHTMLAttributes<HTMLImageElement> {
  src: string;
  size: number;
}

// Only resize recognized square artwork. Leave signed URLs and local files intact.
function coverSource(src: string, size: number) {
  if (!/^https:\/\/(?:lh3\.googleusercontent\.com|yt3\.(?:googleusercontent\.com|ggpht\.com))\//i.test(src)) return src;
  const pixels = Math.min(1024, Math.ceil(size * window.devicePixelRatio / 64) * 64);
  return src.replace(/=w(\d+)-h(\d+)(?=[-\w]*$)/, (original, w, h) =>
    w === h && Number(w) < pixels ? `=w${pixels}-h${pixels}` : original
  );
}

export function CoverImage({ src, size, onError, ...props }: CoverProps) {
  const [failed, setFailed] = useState("");
  const candidate = coverSource(src, size);
  const selected = candidate === failed ? src : candidate;
  return (
    <img
      {...props}
      src={selected}
      onError={event => {
        if (selected !== src) setFailed(candidate);
        else onError?.(event);
      }}
    />
  );
}
