import type { StarmapMarker } from "@/frontend/components/Starmap/hangar";
import type { IconDefinition } from "@fortawesome/free-solid-svg-icons";

/** A pin of the overlay's own, which the web app's map doesn't have. */
export interface LivePin extends StarmapMarker {
  live?: {
    tone: "me" | "squad" | "beacon" | "marker" | "theirs";
    icon: IconDefinition;
    /** Only estimated. */
    faint?: boolean;
    /** Over a place's own marker rather than on a spot in space (src/lib/pinStack.ts). */
    above?: boolean;
  };
}
