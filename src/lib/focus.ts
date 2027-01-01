// While the game is in front, a tap in this window leaves the keyboard with it
// (src-tauri/src/focus.rs). Here: a text field asks for the keyboard when it is
// tapped or opened by a tap, and gives it back after Enter, Escape or a tap elsewhere.
import { invoke } from "@tauri-apps/api/core";

const NO_TEXT = ["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"];
/** Its options close when the keyboard moves, so they open after that. */
const isList = (el: unknown): el is HTMLSelectElement => el instanceof HTMLSelectElement;
const takesText = (el: Element | null) =>
  el instanceof HTMLInputElement ? !NO_TEXT.includes(el.type) : el instanceof HTMLTextAreaElement || (el instanceof HTMLElement && el.isContentEditable);

/** What a tap opens has the focus by then. */
const SETTLE_MS = 50;
const down = new Set<string>();
let held = false;
let giving = false;

const take = () => {
  giving = false;
  return invoke<boolean>("focus_take");
};
/** Not while a key is down: the game would go on with it, and Enter opens its chat. */
const give = () => {
  giving = down.size > 0;
  if (!giving) void invoke("focus_give");
};

/** For what needs keys without a text field, like recording a hotkey. */
export function holdKeyboard(on: boolean) {
  if (!started || held === on) return;
  held = on;
  if (on) void take();
  else give();
}

let started = false;
export function shareKeyboard() {
  started = true;
  let before: Element | null = null;
  window.addEventListener("pointerdown", () => (before = document.activeElement), true);
  window.addEventListener("mousedown", (e) => isList(e.target) && !e.button && e.preventDefault(), true);
  window.addEventListener(
    "click",
    (e) => {
      // By key, by a choice from a list, or the click on the button that Enter in a form stands for.
      if (!e.detail) return;
      const was = before;
      const list = isList(e.target) ? e.target : null;
      window.setTimeout(async () => {
        if (held) return;
        if (list) {
          if (list.disabled) return;
          const took = await take();
          window.setTimeout(
            () => {
              list.focus();
              list.showPicker();
            },
            took ? SETTLE_MS : 0,
          );
          return;
        }
        const now = document.activeElement;
        if (isList(now)) return;
        if (!takesText(now)) give();
        // A field left from before doesn't count, when the tap was for something else.
        else if (now !== was || now === e.target) void take();
      }, SETTLE_MS);
    },
    true,
  );
  // Not at once: the options bring this window to the front once more as they close.
  window.addEventListener("change", (e) => isList(e.target) && window.setTimeout(() => held || give(), 2 * SETTLE_MS), true);
  window.addEventListener(
    "keydown",
    (e) => {
      down.add(e.code);
      if (held || e.isComposing || !takesText(document.activeElement)) return;
      if (e.key === "Escape" || (e.key === "Enter" && document.activeElement instanceof HTMLInputElement)) give();
    },
    true,
  );
  window.addEventListener(
    "keyup",
    (e) => {
      down.delete(e.code);
      if (giving && !held) give();
    },
    true,
  );
  window.addEventListener("blur", () => {
    down.clear();
    giving = false;
  });
}
