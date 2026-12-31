// "ANVL_Carrack" → "Carrack"; variants keep their suffix ("MISC_Prospector_Mining" → "Prospector Mining").
export function shipLabel(className: string): string {
  const parts = className.split("_");
  return (parts.length > 1 && /^[A-Z0-9]{3,5}$/.test(parts[0]) ? parts.slice(1) : parts).join(" ");
}

export type Level = "" | "warn" | "bad";

/** How worrying a hull or health fraction is. */
export const level = (v: number | null): Level => (v === null || v > 0.6 ? "" : v > 0.3 ? "warn" : "bad");
/** Shields drop in every fight, so they only count once nearly gone. */
export const shieldLevel = (v: number | null): Level => (v === null || v > 0.3 ? "" : v > 0.05 ? "warn" : "bad");
/** How worrying a pulse is, in beats a minute. */
export const pulseLevel = (bpm: number | null): Level => ((bpm ?? 0) > 170 ? "bad" : (bpm ?? 0) > 140 ? "warn" : "");
/** The more worrying of two levels. */
export const worse = (a: Level, b: Level): Level => (a === "bad" || b === "bad" ? "bad" : a || b);

/** The hit light blinks while hits land: hold the warning 10 s after the last one. */
export const isUnderFire = (lastHit: string | null | undefined, now: number) => !!lastHit && now - new Date(lastHit).getTime() < 10_000;
