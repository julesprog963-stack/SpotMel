import { useLayoutEffect, useRef } from "react";

export function MiniTitle({ title }: { title: string }) {
  const viewport = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const box = viewport.current;
    const text = box?.firstElementChild as HTMLElement | null;
    if (!box || !text) return;
    let lastOverflow: boolean | null = null;
    let lastWidth = -1;
    let rafId = 0;

    const measure = () => {
      const boxW = box.clientWidth;
      if (boxW <= 0) return;
      // Measure text intrinsic width without feedback from data-scroll toggles
      const textW = text.scrollWidth;
      const overflow = textW > boxW + 1;
      if (overflow !== lastOverflow) {
        lastOverflow = overflow;
        box.toggleAttribute("data-scroll", overflow);
      }
      if (overflow && Math.abs(textW - lastWidth) > 0.5) {
        lastWidth = textW;
        box.style.setProperty("--cycle", Math.max(4, (textW + 26) / 27) + "s");
      }
    };

    const scheduleMeasure = () => {
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        measure();
      });
    };

    // Observe only the outer viewport container so toggling data-scroll on children never loops.
    const observer = new ResizeObserver(scheduleMeasure);
    observer.observe(box);
    measure();
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
      observer.disconnect();
    };
  }, [title]);
  return (
    <strong className="mini-title" ref={viewport}>
      <b>{title}</b><b aria-hidden="true">{title}</b>
    </strong>
  );
}
