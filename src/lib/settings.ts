export const LINUX = navigator.userAgent.includes("Linux");

// Mirrors window::Settings in src-tauri/src/window.rs.
export interface AppSettings {
  version: string;
  startup: boolean;
  hud: boolean;
  hudLocked: boolean;
  hudQuantum: boolean;
  hudPlace: boolean;
}

// Mirrors hotkey::Hotkey.
export interface Hotkey {
  vk: number;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  label: string;
}

// Mirrors DesktopShortcut in src-tauri/src/hotkey/linux.rs.
export interface DesktopShortcut {
  state: "unavailable" | "off" | "on";
  trigger: string;
  configurable: boolean;
  command: string;
}
