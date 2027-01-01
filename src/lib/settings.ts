export const LINUX = navigator.userAgent.includes("Linux");

// Mirrors window::Settings in src-tauri/src/window.rs.
export interface AppSettings {
  version: string;
  startup: boolean;
  hud: boolean;
  hudLocked: boolean;
  hudQuantum: boolean;
  hudPlace: boolean;
  hudScale: number;
  hudSquad: boolean;
  hudSquadScale: number;
  dashboardWithGame: boolean;
  gameKeepsFocus: boolean;
}

// Mirrors hotkey::Hotkey.
export interface Hotkey {
  vk: number;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  label: string;
}

// Mirrors hotkey::Action.
export type HotkeyAction = "search" | "hud" | "mark" | "beacon" | "ship" | "name";

// The "hotkey" event.
export interface HotkeyChange {
  action: HotkeyAction;
  hotkey: Hotkey | null;
}

// Mirrors DesktopShortcut in src-tauri/src/hotkey/linux.rs.
export interface DesktopShortcut {
  state: "unavailable" | "off" | "on";
  trigger: string;
  hudTrigger: string;
  markTrigger: string;
  beaconTrigger: string;
  shipTrigger: string;
  nameTrigger: string;
  configurable: boolean;
  command: string;
}
