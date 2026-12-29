// The contracts of the player's fleets, as src-tauri/src/contracts.rs loads them.
import { onMounted, onUnmounted, ref, watch, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faBoxesStacked, faBullseye, faCartShopping, faFileContract, faHammer, type IconDefinition } from "@fortawesome/free-solid-svg-icons";
import { useSync } from "./sync";

export interface Contract {
  id: string;
  title: string;
  kind: string;
  state: string;
  rewardType: string;
  reward: string;
  rewardRate: string | null;
  maxReward: string;
  deadline: string | null;
  crewCount: number;
  crewLimit: number | null;
  progress: { fraction: number; delivered: string; requested: string; unit: string | null };
  url: string;
}
export interface FleetContracts {
  slug: string;
  name: string;
  mine: Contract[];
  open: Contract[];
}
interface Contracts {
  access: "unlinked" | "no-scope" | "ready";
  problem: string | null;
  /** The slugs of the fleets that couldn't be read. */
  failed: string[];
  fleets: FleetContracts[];
}

const KINDS: Record<string, { title: string; icon: IconDefinition }> = {
  transport: { title: "Transport", icon: faBoxesStacked },
  procurement: { title: "Procurement", icon: faCartShopping },
  crafting: { title: "Crafting", icon: faHammer },
  mission: { title: "Mission", icon: faBullseye },
};
export const kindOf = (kind: string) => KINDS[kind] ?? { title: "Contract", icon: faFileContract };

const number = (decimal: string) => Number(decimal).toLocaleString("en", { maximumFractionDigits: 2 });

/** "120,000 aUEC", "500 aUEC per SCU"; null if it pays nothing. */
export function pays(c: Contract): string | null {
  if (c.rewardType === "none") return null;
  if (c.rewardType !== "per_unit") return `${number(c.reward)} aUEC`;
  if (c.rewardRate !== null) return `${number(c.rewardRate)} aUEC per ${c.progress.unit === "scu" ? "SCU" : "unit"}`;
  return `up to ${number(c.maxReward)} aUEC`;
}

/** "200 of 800 SCU", or the share if the goods are counted differently. */
export function delivered(c: Contract): string {
  const { unit, delivered, requested, fraction } = c.progress;
  if (!unit) return `${Math.floor(fraction * 100)} %`;
  return `${number(delivered)} of ${number(requested)}${unit === "scu" ? " SCU" : ""}`;
}

/** "3 days left", "5 h left", "20 min left". */
export function left(deadline: string | null, now: number): string | null {
  if (!deadline) return null;
  const min = Math.floor((new Date(deadline).getTime() - now) / 60_000);
  if (min < 1) return "deadline is over";
  if (min < 60) return `${min} min left`;
  const hours = Math.floor(min / 60);
  return hours < 48 ? `${hours} h left` : `${Math.floor(hours / 24)} days left`;
}

const LOOK_EVERY = 2 * 60_000;

/** Loads them now and then while `wanted`, and again after a login. */
export function useContracts(wanted: Ref<boolean>) {
  const contracts = ref<Contracts | null>(null);
  const problem = ref<string | null>(null);
  const now = ref(Date.now());
  const { status: sync } = useSync();
  let timer = 0;
  let asked = 0;

  async function load() {
    const mine = ++asked;
    now.value = Date.now();
    if (!wanted.value) return;
    try {
      const found = await invoke<Contracts>("contracts_load");
      if (mine !== asked) return;
      // A fleet that couldn't be read keeps what was there.
      const before = (contracts.value?.fleets ?? []).filter((f) => found.failed.includes(f.slug));
      contracts.value = { ...found, fleets: [...found.fleets, ...before].sort((a, b) => a.name.localeCompare(b.name)) };
      problem.value = found.problem;
    } catch (e) {
      // What was there stays, and says that it may be old.
      if (mine === asked) problem.value = String(e);
    }
  }

  const login = () => `${sync.value?.linked}:${sync.value?.outdatedLogin}:${sync.value?.account?.username}`;
  watch(wanted, load);
  // What one account sees is not for the next.
  watch(login, () => {
    contracts.value = null;
    problem.value = null;
    load();
  });
  onMounted(() => {
    load();
    timer = window.setInterval(load, LOOK_EVERY);
  });
  onUnmounted(() => {
    asked++;
    clearInterval(timer);
  });
  return { contracts, problem, now };
}
