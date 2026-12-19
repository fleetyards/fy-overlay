// The squad as src-tauri/src/squad.rs sends it, and how a member is shown in
// the squad panel and the vitals HUD.
import { shipLabel } from "./ship";

export interface SquadMember {
  id: string;
  username: string;
  status: {
    condition: "ok" | "downed" | "dead" | "unknown";
    since: string | null;
    health: { current: number; max: number } | null;
    ship: { className: string; hull: number | null; shields: number | null; underFire: boolean | null } | null;
  } | null;
  at: string | null;
}

export interface SquadStatus {
  access: "unlinked" | "no-scope" | "unavailable" | "ready";
  squad: { code: string; members: SquadMember[] } | null;
  link: "off" | "connecting" | "live";
  problem: string | null;
  me: string | null;
  sharing: boolean;
  shareLocation: boolean;
  game: boolean;
  playing: boolean;
}

// A member quiet for longer than this has stopped sending, like on the website.
const STALE_MS = 10_000;

const STATES = {
  ok: { tone: "success", text: "OK" },
  downed: { tone: "warning", text: "Downed" },
  dead: { tone: "danger", text: "Dead" },
  unknown: { tone: "neutral", text: "Unknown" },
} as const;

/** m:ss since `since`, or "" without one. */
export function elapsed(since: string | null | undefined, now: number): string {
  if (!since) return "";
  const s = Math.max(0, Math.floor((now - new Date(since).getTime()) / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** One member, ready to show. Fractions are 0–1, null when unknown. */
export function memberView(m: SquadMember, now: number) {
  const s = m.status;
  const quiet = !m.at || now - new Date(m.at).getTime() > STALE_MS;
  const state = !s
    ? { tone: "neutral", text: "Not sharing" }
    : quiet
      ? { tone: "neutral", text: "No signal" }
      : (STATES[s.condition] ?? STATES.unknown);
  return {
    id: m.id,
    name: m.username,
    shared: !!s,
    quiet,
    state,
    needsHelp: !quiet && (s?.condition === "downed" || s?.condition === "dead"),
    downFor: quiet ? "" : elapsed(s?.since, now),
    health: s?.health && s.health.max > 0 ? Math.min(1, s.health.current / s.health.max) : null,
    ship: s ? (s.ship ? shipLabel(s.ship.className) : "On foot") : "–",
    onFoot: !s?.ship,
    hull: s?.ship?.hull ?? null,
    shields: s?.ship?.shields ?? null,
    underFire: !quiet && !!s?.ship?.underFire,
  };
}
