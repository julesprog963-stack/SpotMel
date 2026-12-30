import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { CloudSyncAgent } from "./components/CloudSyncAgent";
import { useSpotMelStore } from "./store/useSpotMelStore";
import "./index.css";
import "./hardware.css";
import "./lcd.css";

const WelcomeScreen = lazy(() =>
  import("./components/WelcomeScreen").then((m) => ({ default: m.WelcomeScreen })),
);

function LazyWelcomeGate() {
  const welcomeDone = useSpotMelStore((s) => s.welcomeDone);
  if (welcomeDone) return null;
  return (
    <Suspense fallback={null}>
      <WelcomeScreen />
    </Suspense>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <CloudSyncAgent />
    <App />
    <LazyWelcomeGate />
  </StrictMode>,
);
