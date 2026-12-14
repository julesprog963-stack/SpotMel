import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { HardDrive } from "lucide-react";
import beachBiolumImg from "../assets/scenes/beach_biolum.webp";
import beachSunsetImg from "../assets/scenes/beach_sunset.webp";
import clubArcadeImg from "../assets/scenes/club_arcade.webp";
import clubRooftopImg from "../assets/scenes/club_rooftop.webp";
import folkPlazaImg from "../assets/scenes/folk_plaza.webp";
import folkTrajineraImg from "../assets/scenes/folk_trajinera.webp";
import discoBallImg from "../assets/profile/disco_ball.webp";
import palmImg from "../assets/profile/palmera.svg";
import palmeraBoomboxImg from "../assets/profile/palmera_boombox.webp";
import palmeraCassetteImg from "../assets/profile/palmera_cassette.webp";
import palmeraHeadphonesImg from "../assets/profile/palmera_headphones.webp";
import palmeraPlanetImg from "../assets/profile/palmera_planet.webp";
import rocketImg from "../assets/profile/rocket.webp";
import starCharmImg from "../assets/profile/star_3d.webp";
import { useSpotMelStore, useT } from "../store/useSpotMelStore";
import { cloudBackupApi, finalizeGoogleConnection } from "../utils/cloudBackupApi";
import { SpotMelSignature } from "./SplashScreen";

const WELCOME_BACKDROPS = [
  clubArcadeImg,
  beachBiolumImg,
  folkPlazaImg,
  clubRooftopImg,
  beachSunsetImg,
  folkTrajineraImg,
];

function GoogleLogoG() {
  return (
    <svg
      className="welcome-google-g"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      aria-hidden="true"
    >
      <path
        fill="#4285F4"
        d="M23.49 12.27c0-.79-.07-1.54-.19-2.27H12v4.51h6.47a5.54 5.54 0 0 1-2.4 3.64v3.02h3.88c2.27-2.09 3.54-5.17 3.54-8.9z"
      />
      <path
        fill="#34A853"
        d="M12 24c3.24 0 5.95-1.07 7.94-2.9l-3.88-3.02c-1.07.72-2.45 1.15-4.06 1.15-3.12 0-5.77-2.11-6.72-4.96H1.27v3.12A12 12 0 0 0 12 24z"
      />
      <path
        fill="#FBBC05"
        d="M5.28 14.27A7.2 7.2 0 0 1 4.9 12c0-.79.14-1.55.38-2.27V6.61H1.27A12 12 0 0 0 0 12c0 1.94.46 3.77 1.27 5.39l4.01-3.12z"
      />
      <path
        fill="#EA4335"
        d="M12 4.77c1.76 0 3.34.61 4.58 1.8l3.44-3.44C17.94 1.19 15.23 0 12 0A12 12 0 0 0 1.27 6.61l4.01 3.12C6.23 6.88 8.88 4.77 12 4.77z"
      />
    </svg>
  );
}

export function WelcomeScreen() {
  const { t } = useT();
  const initialized = useSpotMelStore((s) => s.initialized);
  const welcomeDone = useSpotMelStore((s) => s.welcomeDone);
  const completeWelcome = useSpotMelStore((s) => s.completeWelcome);
  const showToast = useSpotMelStore((s) => s.showToast);
  const setGoogleSyncStatus = useSpotMelStore((s) => s.setGoogleSyncStatus);

  const [connecting, setConnecting] = useState(false);
  const [bgIndex, setBgIndex] = useState(0);
  const wallRef = useRef<HTMLDivElement | null>(null);
  const kick = useRef<(index: number) => void>(() => {});

  useEffect(() => {
    let unsub: (() => void) | null = null;
    void listen<string>("google-auth-error", () => {
      setConnecting(false);
    }).then((fn) => {
      unsub = fn;
    });
    return () => {
      unsub?.();
    };
  }, []);

  // Slow, smooth pixel-art backdrop transition
  useEffect(() => {
    if (!initialized || welcomeDone) return;
    const id = window.setInterval(() => {
      setBgIndex((i) => (i + 1) % WELCOME_BACKDROPS.length);
    }, 6500);
    return () => window.clearInterval(id);
  }, [initialized, welcomeDone]);

  // Exact same spring-cord & pendulum physics as ProfileView's Muro
  useEffect(() => {
    const wall = wallRef.current;
    if (!wall || !initialized || welcomeDone) return;
    const items = Array.from(wall.querySelectorAll<HTMLElement>(".pendant")).map((el, i) => ({
      el,
      angle: i % 2 ? -0.16 : 0.14,
      speed: 0,
      extension: -440,
      velocity: 0,
      delay: [0, 0.13, 0.06, 0.19, 0.09, 0.23, 0.16][i] ?? 0.1,
      length: el.offsetHeight || 120,
    }));
    const reduce = matchMedia("(prefers-reduced-motion: reduce)");
    let frame = 0;
    let last = 0;
    let elapsed = 0;
    let visible = false;
    let bias = 0;
    let tilt = 0;
    let previous = 0;

    function tick(now: number) {
      const dt = Math.min(0.04, last ? (now - last) / 1000 : 0.016);
      last = now;
      elapsed += dt;
      tilt += (bias - tilt) * (1 - Math.exp(-dt * 6));
      wall!.style.setProperty("--lean", `${tilt * 42}deg`);
      items.forEach((p, i) => {
        if (elapsed < p.delay) return;
        const steps = Math.ceil(dt * 120);
        const h = dt / steps;
        for (let k = 0; k < steps; k++) {
          p.velocity += (-156 * p.extension - 14 * p.velocity) * h;
          p.extension += p.velocity * h;
          const gravity = 3600 / Math.max(65, p.length + p.extension);
          p.speed += (-gravity * Math.sin(p.angle - tilt) - 1.45 * p.speed + 0.25 * Math.sin(elapsed * 2 + i)) * h;
          p.angle += p.speed * h;
          const stop = i === 4 ? 0.19 : i > 4 ? 0.16 : 0.32;
          if (Math.abs(p.angle) > stop) {
            p.angle = Math.sign(p.angle) * stop;
            p.speed *= -0.46;
          }
        }
        p.el.style.transform = `translateY(${p.extension}px) rotate(${p.angle}rad)`;
      });
      frame = requestAnimationFrame(tick);
    }

    function sync() {
      cancelAnimationFrame(frame);
      last = 0;
      if (reduce.matches) {
        items.forEach((p) => p.el.style.removeProperty("transform"));
        wall!.style.removeProperty("--lean");
        return;
      }
      if (visible && !document.hidden) frame = requestAnimationFrame(tick);
    }

    kick.current = (i: number) => {
      const p = items[i];
      if (!p) return;
      p.speed += (p.angle >= 0 ? -1 : 1) * (i > 4 ? 2.4 : 4.2);
      p.velocity += 220;
    };

    const observer = new IntersectionObserver(
      (entries) => {
        visible = entries[0].isIntersecting;
        sync();
      },
      { threshold: 0.05 },
    );
    observer.observe(wall);
    const resize = new ResizeObserver(() =>
      items.forEach((p) => {
        p.length = p.el.offsetHeight || 120;
      }),
    );
    resize.observe(wall);

    const orientation = (e: DeviceOrientationEvent) => {
      if (e.gamma != null) bias = Math.max(-0.22, Math.min(0.22, (e.gamma / 45) * 0.22));
    };
    const motion = (e: DeviceMotionEvent) => {
      const x = e.accelerationIncludingGravity?.x ?? 0;
      const y = e.accelerationIncludingGravity?.y ?? 0;
      const delta = Math.abs(x + y - previous);
      previous = x + y;
      if (delta > 3) {
        items.forEach((p, i) => {
          p.speed += Math.max(-5, Math.min(5, (delta / 8) * (i % 2 ? -1 : 1)));
        });
      }
    };
    const mouse = (e: PointerEvent) => {
      if (e.pointerType !== "mouse") return;
      const box = wall.getBoundingClientRect();
      bias = ((e.clientX - box.left) / box.width - 0.5) * 0.24;
    };
    const reset = () => {
      bias = 0;
    };

    window.addEventListener("deviceorientation", orientation);
    window.addEventListener("devicemotion", motion);
    document.addEventListener("visibilitychange", sync);
    reduce.addEventListener("change", sync);
    wall.addEventListener("pointermove", mouse);
    wall.addEventListener("pointerleave", reset);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      resize.disconnect();
      window.removeEventListener("deviceorientation", orientation);
      window.removeEventListener("devicemotion", motion);
      document.removeEventListener("visibilitychange", sync);
      reduce.removeEventListener("change", sync);
      wall.removeEventListener("pointermove", mouse);
      wall.removeEventListener("pointerleave", reset);
    };
  }, [initialized, welcomeDone]);

  if (!initialized || welcomeDone) {
    return null;
  }

  const handleGoogleSignIn = async () => {
    setConnecting(true);
    try {
      const desktopStatus = await cloudBackupApi.startGoogleLogin();
      if (desktopStatus) {
        const { status: finalStatus, restored } = await finalizeGoogleConnection(desktopStatus);
        setGoogleSyncStatus(finalStatus);
        showToast(
          restored
            ? t("welcome.restoredLoginToast")
            : t("sync.connectedToast", { email: finalStatus.email || "Google" }),
        );
        completeWelcome();
      }
    } catch (e) {
      showToast(String(e));
      setConnecting(false);
    }
  };

  const ornaments = [
    discoBallImg,
    starCharmImg,
    palmImg,
    palmeraPlanetImg,
    palmeraHeadphonesImg,
    palmeraCassetteImg,
    palmeraBoomboxImg,
  ];

  return (
    <div
      className="welcome-gate"
      role="dialog"
      aria-modal="true"
      aria-label="SpotMel"
    >
      <div className="welcome-cosmos" aria-hidden="true">
        {WELCOME_BACKDROPS.map((src, idx) => (
          <img
            key={src}
            src={src}
            alt=""
            className="welcome-scene-bg"
            data-active={idx === bgIndex}
            decoding="async"
          />
        ))}
        <span className="welcome-scene-scrim" />
        <span className="welcome-stars" />
      </div>

      <div ref={wallRef} className="welcome-wall-stage">
        <div className="welcome-rocket-lane" aria-hidden="true">
          <span className="welcome-rocket-trail" />
          <img src={rocketImg} alt="" className="welcome-prop-rocket" decoding="async" />
        </div>

        <div className="welcome-ornaments-layer">
          {ornaments.map((src, i) => (
            <button
              key={i}
              type="button"
              className={`pendant ornament-${i}`}
              tabIndex={-1}
              aria-hidden="true"
              onClick={() => kick.current(i)}
            >
              <img src={src} alt="" decoding="async" />
            </button>
          ))}
        </div>

        <div className="welcome-stage-content">
          <header className="welcome-hero">
            <div className="welcome-brand-float">
              <div className="welcome-sig-badge">
                <SpotMelSignature className="welcome-logo-svg" />
              </div>
              <span className="welcome-wordmark">SpotMel</span>
            </div>

            <div className="welcome-copy">
              <h1>{t("welcome.headline")}</h1>
            </div>
          </header>

          <div className="welcome-choices">
            <button
              type="button"
              className="welcome-choice-btn primary"
              disabled={connecting}
              onClick={() => void handleGoogleSignIn()}
            >
              <span className="welcome-google-badge">
                <GoogleLogoG />
              </span>
              <span>{connecting ? t("welcome.googleBusy") : t("welcome.googleTitle")}</span>
            </button>

            <button
              type="button"
              className="welcome-choice-btn secondary"
              disabled={connecting}
              onClick={completeWelcome}
            >
              <HardDrive size={20} />
              <span>{t("welcome.localTitle")}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
