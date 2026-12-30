// The CORSAIR Xeneon Edge is a touch screen with pixels almost twice as dense
// as a usual monitor's. On one, src/edge.css makes what is tapped finger-sized.
import { getCurrentWindow } from "@tauri-apps/api/window";

/** About 7 mm on the Edge, in its own pixels. */
const TAP = 52;
/** Where the desktop already enlarges everything, still no smaller than this. */
const LEAST = 40;

/** 2560×720, either way round, like `edge` in src-tauri/src/dashboard.rs. The size may be rounded to CSS pixels. */
export function isEdge(width: number, height: number, scale: number): boolean {
  const is = (v: number, size: number) => Math.abs(v * scale - size) <= scale;
  return (is(width, 2560) && is(height, 720)) || (is(width, 720) && is(height, 2560));
}

/** Follows the window from screen to screen. */
export function followEdge() {
  const root = document.documentElement;
  const look = () => {
    const scale = window.devicePixelRatio || 1;
    root.classList.toggle("edge", isEdge(screen.width, screen.height, scale));
    root.style.setProperty("--tap", `${Math.max(LEAST, Math.round(TAP / scale))}px`);
  };
  look();
  window.addEventListener("resize", look);
  getCurrentWindow().onMoved(look).catch((e) => console.error("[edge]", e));
}
