// What the flight instruments show, from the game's telemetry.
import type { Vehicle } from "./telemetry";

type Instruments = NonNullable<NonNullable<Vehicle["flight"]>["instruments"]>;

/** How far down a ship's radar finds the ground. Higher up, the game sends the altitude again instead. */
const RADAR_REACH = 500;
/** Anything above is the game's way to say there is none, as in space. */
const NONE = 1e30;

export interface Height {
  /** Over the ground, or null when the radar doesn't reach it. */
  ground: number | null;
  /** Over the zero level of the planet or moon; null in space. */
  altitude: number | null;
}

/** The game has no flag for a radar that finds no ground: it then sends the altitude, a frame old, or the largest number. */
export function heightOf(i: Pick<Instruments, "altitude" | "radar_altitude">): Height {
  const altitude = typeof i.altitude === "number" && Math.abs(i.altitude) < NONE ? i.altitude : null;
  const radar = i.radar_altitude;
  const echo = altitude !== null && radar > 50 && Math.abs(altitude - radar) <= Math.max(3, Math.abs(altitude) * 0.003);
  return { altitude, ground: radar >= 0 && radar <= RADAR_REACH && !echo ? radar : null };
}

const POINTS = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
export const compassPoint = (heading: number) => POINTS[Math.round((((heading % 360) + 360) % 360) / 45) % 8];
const CARDINALS: Record<number, string> = { 0: "N", 90: "E", 180: "S", 270: "W" };

export interface Tick { /** Where, in degrees from straight ahead. */ at: number; label: string | null; cardinal: boolean; north: boolean }

/** A compass's marks, every ten degrees, up to `reach` to both sides of the heading. */
export function compassTicks(heading: number, reach = 180): Tick[] {
  const ticks: Tick[] = [];
  for (let d = 0; d < 360; d += 10) {
    const at = ((((d - heading) % 360) + 540) % 360) - 180;
    if (Math.abs(at) > reach) continue;
    ticks.push({ at, label: d % 30 ? null : (CARDINALS[d] ?? String(d)), cardinal: d in CARDINALS, north: d === 0 });
  }
  return ticks;
}
