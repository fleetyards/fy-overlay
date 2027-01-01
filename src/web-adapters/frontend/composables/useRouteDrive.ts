// The quantum drive a route is flown with, as the web app's: the ship's stock
// drive, or the one in a loadout of the player's own ship of that model.
import { useQueries, useQuery } from "@tanstack/vue-query";
import { invoke } from "@tauri-apps/api/core";
import type { MaybeRefOrGetter } from "vue";
import { craftedComponent } from "@/frontend/composables/craftedComponent";
import { NEUTRAL_QUALITY } from "@/frontend/composables/useQualityRamp";
import { findQuantumDrive } from "@/frontend/utils/quantumDrive";
import type { RouteDrive } from "@/frontend/utils/quantumRoute";
import type { BlueprintCostSlot, Hardpoint } from "@/services/fyApi";
import { everyPlace, fitOf, Known, type Crafted, type Item, type Module, type Place, type Slot } from "../../../lib/fitting";
import { ask } from "../../account";
import { shipTitle, type HangarShip } from "../../../lib/hangar";
import type { Loadout } from "../../../lib/loadout";

interface Ship {
  name: string;
  slug: string;
  metrics: { quantumFuelTankSize: number | null };
  hardpoints: Hardpoint[];
}
type CraftedItem = Item & { crafted?: Crafted & { blueprintSlug: string } };

export interface RouteLoadoutOption {
  id: string;
  name: string;
  ship: HangarShip;
  loadout: Loadout;
}

const asHardpoint = ({ slot, part, below }: Place): Hardpoint => ({ category: slot.category, component: part, hardpoints: below.map(asHardpoint) });

/** The ship as the loadout has it. Crafted drives go by what their materials made of them. */
async function fitted({ ship, loadout }: RouteLoadoutOption): Promise<Hardpoint[]> {
  const [{ slots, modules }, saved] = await Promise.all([
    invoke<{ slots: Slot[]; modules: Module[] }>("ship_fitting", { slug: ship.slug }),
    ask<{ slots: Slot[] }>("ship_loadout", { vehicleId: ship.id, loadoutId: loadout.id }),
  ]);
  const known = new Known(slots, modules);
  known.learn(saved.slots);
  const tree = known.resolve(fitOf(loadout.items, modules));
  for (const place of everyPlace(tree)) {
    if (!place.crafted || !place.part || place.slot.category !== "quantumdrive") continue;
    const crafted = (loadout.items as CraftedItem[]).find((i) => i.slotPath === place.path)?.crafted;
    if (!crafted) continue;
    const { costSlots } = await invoke<{ costSlots?: BlueprintCostSlot[] }>("map_blueprint", { slug: crafted.blueprintSlug });
    const quality = (at: number) => crafted.qualities.find((q) => q.position === at)?.quality ?? NEUTRAL_QUALITY;
    place.part = { ...place.part, ...craftedComponent(place.part, costSlots ?? [], quality) } as typeof place.part;
  }
  return tree.map(asHardpoint);
}

export const useRouteDrive = ({ modelSlug, loadoutId }: { modelSlug: MaybeRefOrGetter<string | undefined>; loadoutId: MaybeRefOrGetter<string | undefined> }) => {
  const slug = () => toValue(modelSlug) ?? "";

  const { data, isLoading: modelLoading } = useQuery(computed(() => ({
    queryKey: ["ship", slug()],
    queryFn: () => invoke<Ship>("map_ship", { slug: slug() }),
    enabled: !!slug(),
  })));
  const model = computed(() => (slug() ? data.value : undefined));

  const { data: hangar, isLoading: hangarLoading, isError: hangarFailed } = useQuery(computed(() => ({
    queryKey: ["hangar"],
    queryFn: async () => (await ask<{ ships: HangarShip[] }>("hangar_ships")).ships,
    enabled: !!slug(),
    retry: false,
  })));
  const ships = computed(() => (slug() ? (hangar.value ?? []).filter((s) => s.slug === slug()) : []));

  const loadouts = useQueries({
    queries: computed(() =>
      ships.value.map((ship) => ({
        queryKey: ["loadouts", ship.id],
        queryFn: () => ask<Loadout[]>("ship_loadouts", { vehicleId: ship.id }),
        retry: false,
      })),
    ),
  });

  const loadoutOptions = computed<RouteLoadoutOption[]>(() =>
    loadouts.value.flatMap((result, at) => {
      const ship = ships.value[at];
      if (!ship) return [];
      // A link to a build elsewhere doesn't say what it fits.
      return (result.data ?? [])
        .filter((loadout) => loadout.kind === "fleetyards")
        .map((loadout) => ({ id: loadout.id, name: [shipTitle(ship), loadout.name].filter(Boolean).join(" · "), ship, loadout }));
    }),
  );

  const selected = computed(() => loadoutOptions.value.find((option) => option.id === toValue(loadoutId)));
  const { data: hardpoints, isLoading: fittingLoading, isError: fittingFailed } = useQuery(computed(() => ({
    queryKey: ["fitted", selected.value?.id, selected.value?.loadout.items],
    queryFn: () => fitted(selected.value!),
    enabled: !!selected.value,
  })));

  // The stock drive in the meantime would read as the loadout's.
  const loadoutsLoading = computed(() => !!toValue(loadoutId) && (hangarLoading.value || loadouts.value.some((result) => result.isLoading)));
  const missingLoadout = computed(() => !!toValue(loadoutId) && !loadoutsLoading.value && (!selected.value || fittingFailed.value));
  const loadoutsFailed = computed(() => missingLoadout.value && (hangarFailed.value || fittingFailed.value || loadouts.value.some((result) => result.isError)));
  const loading = computed(() => modelLoading.value || loadoutsLoading.value || (!!selected.value && fittingLoading.value));

  const drive = computed<RouteDrive | null>(() => {
    if (!model.value || loading.value) return null;
    const typeData = findQuantumDrive(selected.value && !fittingFailed.value ? hardpoints.value : model.value.hardpoints);
    return typeData?.driveSpeed ? { typeData, tankSize: model.value.metrics.quantumFuelTankSize ?? null } : null;
  });

  return { model, drive, loadoutOptions, missingLoadout, loadoutsFailed, loading };
};
