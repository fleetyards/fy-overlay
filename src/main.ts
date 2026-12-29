import { createApp } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.vue";
import AppWindow from "./AppWindow.vue";
import Dashboard from "./Dashboard.vue";
import MapWindow from "./MapWindow.vue";
import SquadHud from "./SquadHud.vue";
import TelemetryDashboard from "./TelemetryDashboard.vue";
import VitalsHud from "./VitalsHud.vue";
import { followTheme } from "./lib/theme";
import "./style.css";
import "./theme.css";

// One bundle, seven windows: the main window ("app"), the quick search over the
// game ("main"), the vitals HUD, its squad list, the dashboard, the map and the
// telemetry inspector.
const WINDOWS: Record<string, object> = { app: AppWindow, dashboard: Dashboard, map: MapWindow, telemetry: TelemetryDashboard, vitals: VitalsHud, squad: SquadHud };
const { label } = getCurrentWindow();
// First the look, so no window flashes in the default one.
followTheme(label)
  .catch((e) => console.error("[theme]", e))
  .then(() => createApp(WINDOWS[label] ?? App).mount("#app"));

// A desktop that can't show see-through windows paints black around rounded
// corners, so the overlays get square ones there.
const transparent = (on: boolean) => document.documentElement.classList.toggle("opaque", !on);
listen<boolean>("transparent", (e) => transparent(e.payload));
invoke<boolean>("app_transparent").then(transparent);
