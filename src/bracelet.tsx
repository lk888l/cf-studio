import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { KnobBracelet } from "./components/knob/KnobBracelet";

const channel = new URLSearchParams(location.search).get("channel");
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <KnobBracelet channelId={channel === null ? null : Number(channel)} />
  </StrictMode>,
);
