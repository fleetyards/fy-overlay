// The squad as src-tauri/src/squad.rs sends it, and how a member is shown in
// the squad panel and the vitals HUD.
import { shipLabel } from "./ship";

export interface Place {
  id: string;
  displayName: string | null;
  /** A location's path from the system, this place last. Not on a destination, nor from older overlays. */
  hierarchy?: Place[];
}

export interface SquadMember {
  id: string;
  username: string;
  status: {
    condition: "ok" | "downed" | "dead" | "unknown";
    since: string | null;
    health: { current: number; max: number } | null;
    ship: { className: string; hull: number | null; shields: number | null; underFire: boolean | null } | null;
    /** Only from members who share where they are. */
    location: Place | null;
    /** Only while travelling; the destination like the location. */
    quantumTravel: { etaSeconds: number | null; destination: Place | null } | null;
    /** The game server they play on; not from the website or older overlays. */
    shard?: string | null;
  } | null;
  at: string | null;
  /** Class name of the ship they are in, or were in last. */
  lastShip: string | null;
}

/** A fleet event the player is confirmed for. */
export interface SquadEvent {
  id: string;
  occurrenceDate: string | null;
  title: string;
  fleet: { name: string };
  opensAt: string;
  startsAt: string;
  endsAt: string;
  left: boolean;
}

export interface SquadStatus {
  access: "unlinked" | "no-scope" | "unavailable" | "ready";
  squad: {
    code: string;
    event: { id: string; occurrenceDate: string | null; title: string; endsAt: string } | null;
    members: SquadMember[];
  } | null;
  link: "off" | "connecting" | "live";
  problem: string | null;
  me: string | null;
  sharing: boolean;
  shareLocation: boolean;
  shareLocationEvents: boolean;
  joinEvents: boolean;
  events: SquadEvent[];
  game: boolean;
  playing: boolean;
  /** The server the player is on, while the game says. */
  shard: string | null;
}

// A member quiet for longer than this has stopped sending, like on the website.
const STALE_MS = 10_000;

const STATES = {
  ok: { tone: "success", text: "OK" },
  downed: { tone: "warning", text: "Downed" },
  dead: { tone: "danger", text: "Dead" },
  unknown: { tone: "neutral", text: "Unknown" },
} as const;

const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

/** m:ss since `since`, or "" without one. */
export function elapsed(since: string | null | undefined, now: number): string {
  return since ? clock(Math.max(0, Math.floor((now - new Date(since).getTime()) / 1000))) : "";
}

/** m:ss until `at`, or "" without one. */
export function remaining(at: number | null, now: number): string {
  return at === null ? "" : clock(Math.max(0, Math.ceil((at - now) / 1000)));
}

/** One member, ready to show. Fractions are 0–1, null when unknown. */
/** System › planet › place, or just the place from an older overlay. */
export function placePath(p: Place | null | undefined): string | null {
  if (!p) return null;
  const names = (p.hierarchy?.length ? p.hierarchy : [p]).map((s) => s.displayName).filter(Boolean);
  return names.length ? names.join(" › ") : null;
}

/** Whether a member plays on the player's server: null while either is unknown. */
export function sameServer(m: SquadMember, own: string | null | undefined): boolean | null {
  const theirs = m.status?.shard;
  return own && theirs ? own === theirs : null;
}

/** `shard` is the player's own server. */
export function memberView(m: SquadMember, now: number, shard?: string | null) {
  const s = m.status;
  const quiet = !m.at || now - new Date(m.at).getTime() > STALE_MS;
  const state = !s
    ? { tone: "neutral", text: "Not sharing" }
    : quiet
      ? { tone: "neutral", text: "No signal" }
      : (STATES[s.condition] ?? STATES.unknown);
  const travel = quiet ? null : s?.quantumTravel;
  const arrives = travel && m.at && travel.etaSeconds !== null ? new Date(m.at).getTime() + travel.etaSeconds * 1000 : null;
  return {
    id: m.id,
    name: m.username,
    shared: !!s,
    quiet,
    state,
    needsHelp: !quiet && (s?.condition === "downed" || s?.condition === "dead"),
    downFor: quiet ? "" : elapsed(s?.since, now),
    health: s?.health && s.health.max > 0 ? Math.min(1, s.health.current / s.health.max) : null,
    onFoot: !s?.ship,
    lastShip: m.lastShip,
    hull: s?.ship?.hull ?? null,
    shields: s?.ship?.shields ?? null,
    underFire: !quiet && !!s?.ship?.underFire,
    place: s?.location?.displayName ?? null,
    placePath: placePath(s?.location),
    sameServer: quiet ? null : sameServer(m, shard),
    jump: travel ? { to: travel.destination?.displayName ?? null, arrives, left: remaining(arrives, now) } : null,
  };
}

// The same jump arrives at the same time for everybody, but for the way the news takes.
const SAME_JUMP_MS = 5000;

/**
 * Where a ship is or is going, if that is the same for everybody on it. Two
 * ships of a type are one group, so with any doubt there is no answer.
 */
export function whereabouts(members: ReturnType<typeof memberView>[]): { name: string; left: string } | null {
  const aboard = members.filter((m) => !m.quiet && (!m.onFoot || m.jump));
  if (!aboard.length) return null;
  const jumps = aboard.flatMap((m) => m.jump ?? []);
  if (jumps.length) {
    const arrivals = jumps.flatMap((j) => j.arrives ?? []);
    const names = new Set(jumps.flatMap((j) => j.to ?? []));
    const together = Math.max(...arrivals) - Math.min(...arrivals) <= SAME_JUMP_MS;
    if (jumps.length < aboard.length || names.size > 1 || (jumps.length > 1 && (arrivals.length < jumps.length || !together))) return null;
    return { name: [...names][0] ?? "Quantum travel", left: jumps[0].left };
  }
  const place = aboard[0].place;
  return place && aboard.every((m) => m.place === place) ? { name: place, left: "" } : null;
}

/**
 * Members by the ship they are in or were in last, those without one at the
 * end. The status only carries the type of ship, so two crews in the same type
 * end up together.
 */
export function byShip<T extends { lastShip: string | null; onFoot: boolean; quiet: boolean }>(members: T[]) {
  const groups = new Map<string | null, T[]>();
  for (const m of members) groups.set(m.lastShip, [...(groups.get(m.lastShip) ?? []), m]);
  return [...groups]
    .map(([ship, list]) => ({
      key: ship ?? "",
      label: ship ? shipLabel(ship) : "No ship yet",
      aboard: list.filter((m) => !m.onFoot && !m.quiet).length,
      members: list,
    }))
    .sort((a, b) => Number(!a.key) - Number(!b.key) || a.label.localeCompare(b.label));
}

const MAX_CREWS = 5;

/**
 * For a large squad: only the biggest groups of two or more by themselves and
 * everybody else together, or the groups would take more room than the members.
 */
export function crews<T extends { lastShip: string | null; onFoot: boolean; quiet: boolean }>(members: T[]) {
  const groups = byShip(members).filter((g) => g.key && g.members.length > 1);
  const biggest = new Set([...groups].sort((a, b) => b.members.length - a.members.length).slice(0, MAX_CREWS));
  const shown = groups.filter((g) => biggest.has(g));
  const inCrew = new Set(shown.flatMap((g) => g.members));
  const others = members.filter((m) => !inCrew.has(m));
  const label = shown.length ? "Others" : "Squad";
  return [...shown, ...(others.length ? [{ key: "", label, members: others }] : [])].map(({ key, label, members }) => ({ key, label, members }));
}

/** The events that aren't over, ready to show. */
export function eventViews(s: SquadStatus, now: number) {
  return s.events
    .filter((e) => new Date(e.endsAt).getTime() > now)
    .map((e) => {
      const minutes = Math.ceil((new Date(e.startsAt).getTime() - now) / 60_000);
      const own = s.squad?.event;
      return {
        id: e.id,
        key: `${e.id}:${e.occurrenceDate ?? ""}`,
        title: e.title,
        fleet: e.fleet.name,
        when: minutes > 0 ? `in ${minutes} min` : "running",
        running: minutes <= 0,
        open: new Date(e.opensAt).getTime() <= now,
        joined: !!own && own.id === e.id && own.occurrenceDate === e.occurrenceDate,
        left: e.left,
      };
    });
}
