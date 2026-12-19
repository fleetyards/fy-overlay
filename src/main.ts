import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.vue";
import TelemetryDashboard from "./TelemetryDashboard.vue";
import VitalsHud from "./VitalsHud.vue";
import "./style.css";

// One bundle, three windows: the overlay ("main"), the telemetry dashboard and the vitals HUD.
const label = getCurrentWindow().label;
createApp(label === "telemetry" ? TelemetryDashboard : label === "vitals" ? VitalsHud : App).mount("#app");
