import { openUrl as open } from "@tauri-apps/plugin-opener";

export function openUrl(url: string) {
  open(url).catch((err) => console.error("could not open", url, err));
}
