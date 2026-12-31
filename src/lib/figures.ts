// The figures parts are ranked by, read from their game data as on fleetyards.net (GPLv3, fleetyards/fleetyards).
import type { Part } from "./fitting";

export interface Figure {
  key: string;
  label: string;
  value: number;
  text: string;
  /** Less of it is better. */
  less?: boolean;
  /** Two parts have twice as much of it. */
  adds?: boolean;
  /** What a ship's own figure is called that comes from its best part alone. */
  best?: string;
}

type Data = Record<string, any>;
const n = (v: number, digits = 0) => v.toLocaleString("en", { maximumFractionDigits: digits });
const sum = (damage?: Record<string, unknown>) => Object.values(damage ?? {}).reduce<number>((s, v) => s + (typeof v === "number" ? v : 0), 0);

/** [key, label, value, unit, options] */
type Row = [string, string, unknown, string?, { less?: boolean; adds?: boolean; best?: string; digits?: number; per?: number }?];

function rows(type: string | undefined, d: Data): Row[] {
  switch (type) {
    case "WeaponGun":
      return [
        ["dps", "DPS", d.damagePerSecond ? sum(d.damagePerSecond) : d.fireRate ? (sum(d.damagePerShot) * (d.pelletsPerShot || 1) * d.fireRate) / 60 : 0, "", { adds: true }],
        ["ammo", "Ammo", d.maxAmmo],
        ["fireRate", "Fire rate", d.fireRate, "rpm"],
        ["speed", "Speed", d.speed, "m/s"],
        ["range", "Range", d.range, "m"],
      ];
    case "WeaponMining":
      return [["fracture", "Laser power", d.mining?.fracturePowerMax]];
    case "Missile":
    case "Bomb":
      return [
        ["damage", type === "Bomb" ? "Bomb damage" : "Missile damage", sum(d.damagePerShot), "", { adds: true }],
        ["lockTime", "Lock time", d.lockTime, "s", { less: true, digits: 1 }],
        ["speed", "Speed", d.speed, "m/s"],
        ["range", "Range", d.range, "km", { per: 1000, digits: 1 }],
      ];
    case "Shield":
      return [
        ["shield", "Shield HP", d.maxHealth, "", { adds: true }],
        ["regenTime", "Full in", d.maxHealth && d.maxRegen ? d.maxHealth / d.maxRegen : 0, "s", { less: true, digits: 1 }],
        ["downed", "Down for", d.downedRegenDelay, "s", { less: true, digits: 1 }],
      ];
    case "Cooler":
      return [
        ["cooling", "Cooling", d.coolingRate, "", { adds: true }],
        ["ir", "IR signature", d.signatureIr, "", { less: true, adds: true }],
      ];
    case "PowerPlant":
      return [
        ["power", "Power", d.powerBase, "", { adds: true }],
        ["em", "EM signature", d.signatureEm, "", { less: true, adds: true }],
      ];
    case "QuantumDrive":
      return [
        ["quantumSpeed", "Speed", d.driveSpeed, "Mm/s", { per: 1e6, best: "Quantum speed" }],
        ["fuel", "Fuel use", d.quantumFuelConsumption, "mSCU/Gm", { less: true }],
        ["spool", "Spool-up", d.spoolUpTime, "s", { less: true, digits: 1 }],
        ["cooldown", "Cooldown", d.cooldownTime, "s", { less: true, digits: 1 }],
      ];
    case "Radar":
      return [["aim", "Aim assist", d.aimAssistRange, "m"]];
    case "LifeSupportGenerator":
      return [["air", "Life support", d.lifeSupportGeneration, "/s", { digits: 3 }]];
    case "FlightController":
      return [
        ["scm", "SCM", d.scmSpeed, "m/s"],
        ["boost", "Boost", d.scmSpeedBoosted, "m/s"],
        ["nav", "NAV", d.maxSpeed, "m/s"],
      ];
    case "TractorBeam":
    case "TowingBeam":
    case "SalvageHead":
      return [];
    default:
      return d.yawSpeed ? [["turn", "Turn rate", d.yawSpeed, "°/s"]] : [];
  }
}

/** The first is the one a part is ranked by. */
export function figuresOf(part: Part | undefined): Figure[] {
  if (!part?.typeData) return [];
  return rows(part.type, part.typeData).flatMap(([key, label, raw, unit = "", { less, adds, best, digits = 0, per = 1 } = {}]) => {
    if (typeof raw !== "number" || !raw) return [];
    return [{ key: `${part.type}.${key}`, label, value: raw, text: `${n(raw / per, digits)}${unit ? ` ${unit}` : ""}`, less, adds, best }];
  });
}

export interface Change { text: string; better: boolean }

/** How far a figure moves, in percent where there was one before. */
export function changeOf(before: Figure | undefined, after: Figure | undefined): Change | null {
  const [was, now] = [before?.value ?? 0, after?.value ?? 0];
  const figure = after ?? before;
  if (!figure || was === now) return null;
  const share = was ? Math.round((now / was - 1) * 100) : null;
  if (share === 0) return null;
  return { text: share === null ? `+${figure.text}` : `${share > 0 ? "+" : "−"}${Math.abs(share)}%`, better: now > was !== !!figure.less };
}

export interface Total { key: string; label: string; value: number; text: string; change: Change | null }

/** What the parts add up to, against what they did before. */
export function totals(parts: Part[], before: Part[]): Total[] {
  const add = (list: Part[]) => {
    const all = new Map<string, Figure>();
    for (const f of list.flatMap(figuresOf)) {
      const held = all.get(f.key);
      if (f.best && f.value > (held?.value ?? 0)) all.set(f.key, { ...f, label: f.best });
      if (!f.adds) continue;
      const value = (held?.value ?? 0) + f.value;
      all.set(f.key, { ...f, value, text: n(value) });
    }
    return all;
  };
  const [now, was] = [add(parts), add(before)];
  return [...new Set([...now.keys(), ...was.keys()])].map((key) => {
    const figure = now.get(key) ?? { ...was.get(key)!, value: 0, text: "0" };
    return { key, label: figure.label, value: figure.value, text: figure.text, change: changeOf(was.get(key), figure) };
  });
}
