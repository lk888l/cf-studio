import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { LiquidGlassProvider } from "./components/LiquidGlass";
import { ProgrammerStudio } from "./components/programmer/ProgrammerStudio";
import "./styles.css";
import "./components/LiquidGlass.css";

const root = document.getElementById("root");
if (!root) throw new Error("无法加载单片机烧录器");

createRoot(root).render(
  <StrictMode>
    <LiquidGlassProvider strength="balanced" reducedMotion={false}>
      <ProgrammerStudio />
    </LiquidGlassProvider>
  </StrictMode>,
);
