import { useEffect, useRef, useState, type CSSProperties } from "react";

interface SplashScreenProps {
  initialized: boolean;
  startingLabel: string;
  onFinish: () => void;
}

const WORDMARK_LETTERS = "SpotMel".split("");

export function SpotMelSignature({ className }: { className: string }) {
  return (
    <svg
      className={className}
      aria-hidden="true"
      viewBox="52 98 408 296"
      fill="none"
      stroke="currentColor"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path
        pathLength="1"
        d="M256 214 151 112v174c-19-7-48-4-65 12-18 17-23 35-11 51 14 20 42 23 65 9 19-11 31-30 31-52V179l85 74 86-74v127c0 22 12 41 31 52 23 14 51 11 65-9 12-16 7-34-11-51-17-16-46-19-66-12V112Z"
      />
      <path
        pathLength="1"
        d="M194 334c9 4 12-12 18-7 6 5 5 32 14 32 8 0 8-14 8-27v-23m22-18v88m24-70v43c0 6 8 11 13 0 4-10 3-28 9-25 5 4 8 9 17 7"
      />
    </svg>
  );
}

export function SplashScreen({ initialized, startingLabel, onFinish }: SplashScreenProps) {
  const [minDrawDone, setMinDrawDone] = useState(false);
  const [showSlowHint, setShowSlowHint] = useState(false);
  const [exiting, setExiting] = useState(false);
  const onFinishRef = useRef(onFinish);

  useEffect(() => {
    onFinishRef.current = onFinish;
  }, [onFinish]);

  useEffect(() => {
    const reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    const drawMs = reducedMotion ? 160 : 1260;

    const drawTimer = window.setTimeout(() => setMinDrawDone(true), drawMs);
    const hintTimer = window.setTimeout(() => setShowSlowHint(true), 1450);

    return () => {
      window.clearTimeout(drawTimer);
      window.clearTimeout(hintTimer);
    };
  }, []);

  useEffect(() => {
    if (!initialized || !minDrawDone) return;
    setExiting(true);
    const doneTimer = window.setTimeout(() => {
      onFinishRef.current();
    }, 280);
    return () => window.clearTimeout(doneTimer);
  }, [initialized, minDrawDone]);

  return (
    <div
      className="splash-screen"
      data-exiting={exiting}
      role="status"
      aria-label="SpotMel"
    >
      <div className="splash-lockup">
        <SpotMelSignature className="splash-signature" />
        <div className="splash-wordmark" aria-label="SpotMel">
          {WORDMARK_LETTERS.map((ch, idx) => (
            <span
              key={idx}
              aria-hidden="true"
              style={{ "--letter": idx } as CSSProperties}
            >
              {ch}
            </span>
          ))}
        </div>
      </div>

      {!initialized && showSlowHint && (
        <div className="splash-status">
          <div className="spinner-xs" />
          <span>{startingLabel}</span>
        </div>
      )}
    </div>
  );
}
