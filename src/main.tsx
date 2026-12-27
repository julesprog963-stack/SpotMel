import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { CloudSyncAgent } from "./components/CloudSyncAgent";
import { WelcomeScreen } from "./components/WelcomeScreen";
import "./index.css";
import "./hardware.css";
import "./lcd.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <CloudSyncAgent />
    <App />
    <WelcomeScreen />
  </StrictMode>
);
