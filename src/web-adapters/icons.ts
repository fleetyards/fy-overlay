// The web app writes its icons as Font Awesome Pro classes, whose files can't
// ship in an open repository. Here the same classes draw the free icon that
// comes closest, as a mask in the colour of the text.
import {
  faArrowRightArrowLeft, faArrowRightToBracket, faArrowUpRightFromSquare, faBoxOpen, faChevronDown, faChevronRight,
  faCircleCheck, faCircleExclamation, faCircleInfo, faCircleNotch, faCircleUser, faCrosshairs, faGamepad, faGasPump, faGem, faHandshakeAngle,
  faHouse, faLocationDot, faMagnifyingGlass, faMinus, faMountain, faPlus, faRocket, faShareNodes, faTableColumns, faTag,
  faTriangleExclamation, faUserGroup, faUsers, faXmark, type IconDefinition,
} from "@fortawesome/free-solid-svg-icons";
import { faCircle } from "@fortawesome/free-regular-svg-icons";

const ICONS: Record<string, IconDefinition> = {
  "arrow-down-arrow-up": faArrowRightArrowLeft,
  "arrow-right-to-bracket": faArrowRightToBracket,
  "arrow-up-right-from-square": faArrowUpRightFromSquare,
  "box-open": faBoxOpen,
  "chevron-down": faChevronDown,
  "chevron-right": faChevronRight,
  "circle-check": faCircleCheck,
  "circle-dashed": faCircle,
  "circle-exclamation": faCircleExclamation,
  "circle-info": faCircleInfo,
  "circle-user": faCircleUser,
  crosshairs: faCrosshairs,
  "gamepad-modern": faGamepad,
  "gas-pump": faGasPump,
  gem: faGem,
  "handshake-angle": faHandshakeAngle,
  house: faHouse,
  "location-dot": faLocationDot,
  "magnifying-glass": faMagnifyingGlass,
  minus: faMinus,
  mountain: faMountain,
  plus: faPlus,
  rocket: faRocket,
  "share-nodes": faShareNodes,
  sidebar: faTableColumns,
  "spinner-third": faCircleNotch,
  tag: faTag,
  "triangle-exclamation": faTriangleExclamation,
  "user-group": faUserGroup,
  users: faUsers,
  xmark: faXmark,
};

const picture = ({ icon: [width, height, , , path] }: IconDefinition) =>
  `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}"><path d="${[path].flat().join(" ")}"/></svg>`)}")`;

const STYLES = `
:where(.fa-light, .fa-duotone) { display: inline-block; flex: none; width: 1.25em; height: 1em; vertical-align: -0.125em; background: currentColor; mask: var(--fa) center / contain no-repeat; }
.fa-arrow-down-arrow-up { rotate: 90deg; }
.fa-spin { animation: fa-spin 1s linear infinite; }
@keyframes fa-spin { to { rotate: 360deg; } }
${Object.entries(ICONS).map(([name, icon]) => `.fa-${name} { --fa: ${picture(icon)}; }`).join("\n")}
`;

/** Once per window. */
export function addIcons() {
  if (document.getElementById("web-icons")) return;
  const style = document.createElement("style");
  style.id = "web-icons";
  style.textContent = STYLES;
  document.head.append(style);
}
