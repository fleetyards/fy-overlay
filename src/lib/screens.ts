import { invoke } from "@tauri-apps/api/core";

export interface Screen {
  id: string;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
  /** The window that asks is on it. */
  here: boolean;
  edge: "wide" | "tall" | null;
}

export const screenName = (s: Screen, i: number) => `${s.edge ? "Xeneon Edge" : `Screen ${i + 1}`} · ${s.width}×${s.height}${s.primary ? ", main" : ""}`;

/** Where the dashboard's own window keeps the screen it fills. */
export const DASHBOARD_SCREEN = "fy-overlay.dashboard-screen";

export const loadScreens = () => invoke<Screen[]>("dashboard_screens").catch((): Screen[] => []);

/** Whether the dashboard's own window would fill a connected screen this window isn't on. */
export async function dashboardHasOtherScreen(): Promise<boolean> {
  let saved: string | null = null;
  try {
    saved = localStorage.getItem(DASHBOARD_SCREEN);
  } catch {
    /* none */
  }
  return !!saved && (await loadScreens()).some((s) => s.id === saved && !s.here);
}
