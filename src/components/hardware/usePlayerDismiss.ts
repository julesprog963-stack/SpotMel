import { useEffect, useRef, useState, type TouchEvent } from "react";

type Gesture = { x: number; y: number; start: number; distance: number; active: boolean };

export function usePlayerDismiss(
  mode: "retro" | "normal",
  disabled: boolean,
  close: () => void,
) {
  const overlay = useRef<HTMLDivElement>(null);
  const gesture = useRef<Gesture | null>(null);
  const [offset, setOffset] = useState<number | null>(null);
  const normal = mode === "normal";

  // React delegates passive touch events. Only intercept downward pulls at the
  // top of the scrollable normal player, before WebView takes over the gesture.
  useEffect(() => {
    const node = overlay.current;
    if (!node || !normal) return;
    function preventScroll(e: globalThis.TouchEvent) {
      const g = gesture.current;
      const t = e.touches[0];
      if (g && t && e.cancelable && e.touches.length === 1 &&
          (g.active || t.clientY - g.y > Math.abs(t.clientX - g.x) * 1.15)) {
        e.preventDefault();
      }
    }
    node.addEventListener("touchmove", preventScroll, { passive: false });
    return () => node.removeEventListener("touchmove", preventScroll);
  }, [normal]);

  function cancel() {
    gesture.current = null;
    setOffset(null);
  }

  function onTouchStart(e: TouchEvent<HTMLDivElement>) {
    cancel();
    if (disabled || e.touches.length !== 1 || !(e.target instanceof Element)) return;
    if (!e.currentTarget.contains(e.target)) return;
    if (normal ? e.target.closest(".sp-scrub-touch, .sp-vol-touch, button, input")
               : e.target.closest(".hw-oled-scrub-touch, .hw-wheel-hitbox")) return;
    if ((e.target.closest(".sp-sheet")?.scrollTop ?? 0) > 0) return;
    const t = e.touches[0];
    gesture.current = { x: t.clientX, y: t.clientY, start: performance.now(), distance: 0, active: false };
  }

  function onTouchMove(e: TouchEvent<HTMLDivElement>) {
    const g = gesture.current;
    if (!g) return;
    if (disabled || e.touches.length !== 1) return cancel();
    const dx = Math.abs(e.touches[0].clientX - g.x);
    const dy = e.touches[0].clientY - g.y;
    if (!g.active) {
      if (dy < -10 || (dx > 16 && dy <= dx * 1.15)) return cancel();
      if (dy <= 10 || dy <= dx * 1.15) return;
      g.active = true;
    }
    g.distance = Math.max(0, Math.round(dy));
    setOffset(g.distance);
  }

  function onTouchEnd() {
    const g = gesture.current;
    cancel();
    if (!g?.active || disabled) return;
    const speed = g.distance / Math.max(1, performance.now() - g.start);
    if (g.distance > (normal ? 115 : 110) || speed > (normal ? 0.55 : 0.52)) close();
  }

  return {
    handlers: { ref: overlay, onTouchStart, onTouchMove, onTouchEnd, onTouchCancel: cancel },
    dragY: offset ?? 0,
    dragging: offset !== null,
  };
}
