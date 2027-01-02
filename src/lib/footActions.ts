// The buttons of the Actions panel: what the game lets the overlay do for the
// player, mostly emotes. The game tells no state of any of it, so they only ask.
import {
  faBed, faChair, faChampagneGlasses, faComment, faDumbbell, faEraser, faFaceAngry, faFaceFrown, faFaceGrimace, faFaceGrinTongue, faFaceGrinWink,
  faFaceKissWinkHeart, faFaceLaughSquint, faFaceMeh, faFaceSadTear, faFaceSurprise, faHand, faHandMiddleFinger, faHandPointRight, faHandPointer,
  faHandsClapping, faHandshake, faHourglassHalf, faKiwiBird, faLightbulb, faMap, faMedal, faMobileScreen, faMusic, faPerson, faPersonPraying, faPersonRays,
  faRocket, faSkull, faSuitcase, faThumbsDown, faThumbsUp, faUserAstronaut, faVolumeHigh, faWind, type IconDefinition,
} from "@fortawesome/free-solid-svg-icons";
import type { ShipAction } from "./shipActions";

interface FootAction extends ShipAction { icon: IconDefinition }
const to = (action: string, title: string, icon: IconDefinition): FootAction => ({ action, title, icon });
const emote = (name: string, icon: IconDefinition) => to(`emote_${name}`, `Emote: ${name}`, icon);

/** By what the button says, as the panel's options list them. The overlay only asks for those in src-tauri/src/actions.rs. */
const ACTIONS = {
  Flashlight: to("toggle_flashlight", "Switch the flashlight on or off", faLightbulb),
  Helmet: to("toggleEquipHelmet", "Put the helmet on or take it off", faUserAstronaut),
  "Wipe visor": to("visor_wipe", "Wipe the visor", faEraser),
  mobiGlas: to("mobiglas", "Open or close the mobiGlas", faMobileScreen),
  Starmap: to("v_starmap", "Open or close the starmap", faMap),
  Inventory: to("pc_pit_inventory", "Open the inventory", faSuitcase),
  Wave: emote("wave", faHand),
  Salute: emote("salute", faMedal),
  Agree: emote("agree", faThumbsUp),
  Disagree: emote("disagree", faThumbsDown),
  Point: emote("point", faHandPointRight),
  Come: emote("come", faHandPointer),
  Greet: emote("greet", faHandshake),
  Wait: emote("wait", faHourglassHalf),
  Clap: emote("clap", faHandsClapping),
  Cheer: emote("cheer", faChampagneGlasses),
  Dance: emote("dance", faMusic),
  Laugh: emote("laugh", faFaceLaughSquint),
  Sit: emote("sit", faChair),
  Sleep: emote("sleep", faBed),
  Bow: emote("bow", faPersonPraying),
  Attention: emote("attention", faPerson),
  "At ease": emote("atease", faPersonRays),
  Launch: emote("launch", faRocket),
  Whistle: emote("whistle", faVolumeHigh),
  Flex: emote("flex", faDumbbell),
  Flirt: emote("flirt", faFaceKissWinkHeart),
  Gasp: emote("gasp", faFaceSurprise),
  Gloat: emote("gloat", faFaceGrinWink),
  Taunt: emote("taunt", faFaceGrinTongue),
  Threaten: emote("threaten", faSkull),
  Angry: emote("angry", faFaceAngry),
  Rude: emote("rude", faHandMiddleFinger),
  Chicken: emote("chicken", faKiwiBird),
  Blah: emote("blah", faComment),
  Bored: emote("bored", faFaceMeh),
  Burp: emote("burp", faFaceGrimace),
  Cry: emote("cry", faFaceSadTear),
  Failure: emote("failure", faFaceFrown),
  Smell: emote("smell", faWind),
} satisfies Record<string, FootAction>;

export type FootTile = keyof typeof ACTIONS;
export const FOOT_TILES = Object.keys(ACTIONS) as FootTile[];
export const DEFAULT_FOOT_TILES: readonly FootTile[] = ["Flashlight", "Helmet", "Wipe visor", "mobiGlas", "Inventory", "Wave", "Salute", "Agree", "Dance"];

/** Null if the game doesn't offer it. */
export function footAction(tile: string, offered: readonly string[]): FootAction | null {
  const found = (ACTIONS as Record<string, FootAction>)[tile];
  return found && offered.includes(found.action) ? found : null;
}
/** All of them, for the example data. */
export const ALL_FOOT_ACTIONS = Object.values(ACTIONS).map((a) => a.action);
