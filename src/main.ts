import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.vue";
import AppWindow from "./AppWindow.vue";
import TelemetryDashboard from "./TelemetryDashboard.vue";
import VitalsHud from "./VitalsHud.vue";
import "./style.css";

// One bundle, four windows: the main window ("app"), the quick search over the
// game ("main"), the vitals HUD and the telemetry dashboard.
const WINDOWS: Record<string, object> = { app: AppWindow, telemetry: TelemetryDashboard, vitals: VitalsHud };
createApp(WINDOWS[getCurrentWindow().label] ?? App).mount("#app");
