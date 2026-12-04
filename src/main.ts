import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.vue";
import TelemetryDashboard from "./TelemetryDashboard.vue";
import "./style.css";

// One bundle, two windows: the overlay ("main") and the telemetry dashboard.
createApp(getCurrentWindow().label === "telemetry" ? TelemetryDashboard : App).mount("#app");
