import { createApp, defineAsyncComponent } from "vue";
import { VueQueryPlugin } from "@tanstack/vue-query";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.vue";
import AppWindow from "./AppWindow.vue";
import Dashboard from "./Dashboard.vue";
import MarkerName from "./MarkerName.vue";
import SquadHud from "./SquadHud.vue";
import ToastHud from "./ToastHud.vue";
import VitalsHud from "./VitalsHud.vue";
import { followEdge } from "./lib/edge";
import { shareKeyboard } from "./lib/focus";
import { LINUX } from "./lib/settings";
import { followTheme } from "./lib/theme";
import "./style.css";
import "./theme.css";
import "./edge.css";
import "./slots.css";
import "./motion.css";

// Only once it is opened: it brings all of three.js.
const MapWindow = defineAsyncComponent(() => import("./MapWindow.vue"));
// One bundle, eight windows: the main window ("app"), the quick search over the
// game ("main"), the vitals HUD, its squad list and its notifications, the name of a new marker, and the
// dashboard and the map when they are moved out of the main window.
const WINDOWS: Record<string, object> = { app: AppWindow, dashboard: Dashboard, map: MapWindow, vitals: VitalsHud, squad: SquadHud, toasts: ToastHud, "marker-name": MarkerName };
// What the map asks for (src/web-adapters). The Rust side keeps what rarely changes.
const QUERIES = { staleTime: 3_600_000, refetchOnWindowFocus: false, networkMode: "always", retry: 1 } as const;
const { label } = getCurrentWindow();
if (["app", "dashboard", "map"].includes(label)) {
  followEdge();
  if (!LINUX) shareKeyboard();
}
// First the look, so no window flashes in the default one.
followTheme(label)
  .catch((e) => console.error("[theme]", e))
  .then(() => createApp(WINDOWS[label] ?? App).use(VueQueryPlugin, { queryClientConfig: { defaultOptions: { queries: QUERIES } } }).mount("#app"));

// A desktop that can't show see-through windows paints black around rounded
// corners, so the overlays get square ones there.
const transparent = (on: boolean) => document.documentElement.classList.toggle("opaque", !on);
listen<boolean>("transparent", (e) => transparent(e.payload));
invoke<boolean>("app_transparent").then(transparent);
