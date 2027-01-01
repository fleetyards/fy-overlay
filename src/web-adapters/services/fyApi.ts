// The part of the web app's API client its map needs: the types as
// swagger/v1/schema.yaml has them, and the calls, which the Rust side makes.
import { invoke } from "@tauri-apps/api/core";
import { queryOptions } from "@tanstack/vue-query";

export enum LocationKindEnum {
  SYSTEM = "system",
  STAR = "star",
  PLANET = "planet",
  MOON = "moon",
  CITY = "city",
  SPACEPORT = "spaceport",
  STATION = "station",
  OUTPOST = "outpost",
  CLINIC = "clinic",
  DISTRICT = "district",
  ASTEROID = "asteroid",
  ANOMALY = "anomaly",
  JUMP_POINT = "jump_point",
  POINT_OF_INTEREST = "point_of_interest",
  NAV_POINT = "nav_point",
  OTHER = "other",
}
export enum LocationAmenityEnum {
  VEHICLE_SERVICES = "vehicle_services",
}
export enum NullableLocationBodyTypeEnum {
  GAS_GIANT = "gas_giant",
  ICE_GIANT = "ice_giant",
  ASTEROID = "asteroid",
  CITY = "city",
}
export enum NullableLocationArmisticeEnum {
  WHOLE = "whole",
  PARTIAL = "partial",
}
export enum MarkerKindEnum {
  SPOT = "spot",
  SHIP = "ship",
  CAVE = "cave",
  OUTPOST = "outpost",
  WRECK = "wreck",
  RESOURCE = "resource",
  DANGER = "danger",
  MEETING = "meeting",
}
export enum HardpointCategoryEnum {
  QUANTUMDRIVE = "quantumdrive",
}
export enum BlueprintRampEnum {
  LINEAR = "linear",
  LINEAR_INTEGER_ADDITIVE = "linear_integer_additive",
}
export enum EquipmentFireModeKindEnum {
  RAPID = "rapid",
  SINGLE = "single",
  BURST = "burst",
  CHARGED = "charged",
  BEAM = "beam",
}

export interface FilterOption {
  label: string;
  value: string;
  category?: string;
}

export interface MediaFile {
  url: string;
  smallUrl?: string;
  mediumUrl?: string;
  largeUrl?: string;
}

// ---- Places -----------------------------------------------------------------

type Vector = [number, number, number];

export interface LocationLink {
  id: string;
  name: string | null;
  slug: string;
  kind: LocationKindEnum;
  parentName: string | null;
}

interface Count {
  count: number;
}
export interface Location extends LocationLink {
  color?: string | null;
  bodyType?: NullableLocationBodyTypeEnum | null;
  description?: string | null;
  image?: MediaFile | null;
  ancestors?: LocationLink[];
  retired: boolean;
  unstable?: boolean;
  lawful?: boolean | null;
  jurisdiction?: string | null;
  armistice?: NullableLocationArmisticeEnum | null;
  trespassAreas?: boolean;
  quantumTravelDestination: boolean;
  childrenCount?: number;
  shopsCount?: number;
  facilities?: { hangars?: Count[]; landingPads?: Count[]; dockingTubes?: number };
  terminals?: { hasFreightElevator?: boolean; maxContainerSize?: number | null }[];
}

export interface LocationStarmapPlace extends LocationLink {
  parentId: string | null;
  position: Vector;
  radius: number | null;
  shownOnStarmap: boolean;
  shownWithParentOnly: boolean;
  alwaysShown: boolean;
  quantumTravelDestination: boolean;
  amenities: LocationAmenityEnum[];
  lagrangePoint: boolean;
  gateway: boolean;
  color: string | null;
  unstable: boolean;
  bodyType: NullableLocationBodyTypeEnum | null;
  armisticeSphere: { position: Vector; radius: number } | null;
  docking: boolean;
  texture: MediaFile | null;
  elevation: MediaFile | null;
  clouds: MediaFile | null;
  ground: MediaFile | null;
}
export interface LocationStarmap {
  system: LocationLink;
  places: LocationStarmapPlace[];
}
export interface LocationJumpPoint {
  location: LocationLink;
  systemId: string;
  destinationName: string;
  destinationSystemId: string | null;
  temporary: boolean;
}

// ---- Who and what is there --------------------------------------------------

export interface HangarStarmapShip {
  vehicleId: string;
  name: string | null;
  modelName: string | null;
  modelSlug: string | null;
  angledView: MediaFile | null;
  locationSyncedAt: string | null;
  location: LocationLink;
  path: string[];
}
export interface HangarStarmapLastSeen {
  location: LocationLink;
  path: string[];
  at: string;
}
export interface HangarStarmap {
  ships: HangarStarmapShip[];
  lastSeen: HangarStarmapLastSeen | null;
}
export interface LocationPerson {
  id: string;
  username: string;
  avatar?: MediaFile;
  online?: boolean;
  currentLocation: LocationLink | null;
  path: string[];
}
export interface Marker {
  id: string;
  name: string;
  note: string;
  kind: MarkerKindEnum;
  near: string | null;
  position: { system: string; body: string | null; pos: Vector };
  squad: boolean;
  friends: boolean;
  fleets: { id: string; name: string }[];
  location: LocationLink | null;
  path: string[];
}
export interface SharedMarker extends Marker {
  user: { username: string };
}

// ---- Ships and their parts --------------------------------------------------

export interface ComponentQuantumDrive {
  driveSpeed?: number;
  stageOneAccelRate?: number;
  stageTwoAccelRate?: number;
  spoolUpTime?: number;
  cooldownTime?: number;
  quantumFuelConsumption?: number;
}
export interface LoadoutComponentRef {
  typeData?: unknown;
}
export interface Component extends LoadoutComponentRef {
  durability?: { health?: number };
  media?: { angledView?: MediaFile; storeImage?: MediaFile };
}
export interface Hardpoint {
  category?: string;
  component?: LoadoutComponentRef;
  hardpoints?: Hardpoint[];
}
export interface BlueprintCostModifier {
  name?: string | null;
  propertyKey?: string | null;
  unitFormat?: string | null;
  ramp?: BlueprintRampEnum;
  startQuality?: number | null;
  endQuality?: number | null;
  modifierAtStart?: number | null;
  modifierAtEnd?: number | null;
  unit?: string | null;
  baseValue?: number | null;
}
export interface BlueprintCostSlot {
  name?: string | null;
  position: number;
  modifiers: BlueprintCostModifier[];
}
// Crafted weapons and armour, which the map knows nothing of.
export type EquipmentFireMode = Record<string, any> & { damagePerSecond?: Record<string, number | undefined> };
export type Equipment = Record<string, any> & { stats?: { fireModes?: EquipmentFireMode[] } };

// ---- Calls ------------------------------------------------------------------

// As the web app's client takes them: whether to ask at all, and again after a failure.
interface Options {
  query?: { enabled?: () => boolean; retry?: boolean };
}

// The API leaves out what is empty.
const whole = (place: LocationStarmapPlace): LocationStarmapPlace => ({
  ...place,
  parentId: place.parentId ?? null,
  radius: place.radius ?? null,
  color: place.color ?? null,
  bodyType: place.bodyType ?? null,
  armisticeSphere: place.armisticeSphere ?? null,
  texture: place.texture ?? null,
  elevation: place.elevation ?? null,
  clouds: place.clouds ?? null,
  ground: place.ground ?? null,
});

export const getLocationStarmapQueryOptions = (slug: string, options: Options = {}) =>
  queryOptions({
    queryKey: ["starmap", slug],
    queryFn: async () => {
      const map = JSON.parse(await invoke<string>("map_places", { system: slug })) as LocationStarmap;
      return { ...map, places: map.places.map(whole) };
    },
    ...options.query,
  });
