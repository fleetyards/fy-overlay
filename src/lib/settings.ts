// Mirrors window::Settings in src-tauri/src/window.rs.
export interface AppSettings {
  version: string;
  startup: boolean;
  hud: boolean;
  hudLocked: boolean;
}

// Mirrors hotkey::Hotkey.
export interface Hotkey {
  vk: number;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  label: string;
}
