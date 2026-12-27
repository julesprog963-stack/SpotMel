import { useLayoutEffect, useRef } from "react";

export function MiniTitle({ title }: { title: string }) {
  const viewport = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const box = viewport.current;
    const text = box?.firstElementChild;
    if (!box || !text) return;
    const measure = () => {
      const width = text.getBoundingClientRect().width;
      const overflow = width > box.clientWidth + 1 && box.clientWidth > 0;
      box.toggleAttribute("data-scroll", overflow);
      box.style.setProperty("--cycle", Math.max(4, (width + 26) / 27) + "s");
    };
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    observer.observe(text);
    measure();
    return () => observer.disconnect();
  }, [title]);
  return (
    <strong className="mini-title" ref={viewport}>
      <b>{title}</b><b aria-hidden="true">{title}</b>
    </strong>
  );
}
