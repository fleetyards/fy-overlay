// `v-fade` on a picture: it fades in once it is there. One that is there already just shows.
// The styles are in src/motion.css.
import type { ObjectDirective } from "vue";

const show = (e: Event) => ((e.currentTarget as HTMLImageElement).dataset.fade = "in");
const look = (img: HTMLImageElement) => {
  if (!img.complete) img.dataset.fade = "waiting";
};

export const vFade: ObjectDirective<HTMLImageElement> = {
  mounted(img) {
    img.addEventListener("load", show);
    img.addEventListener("error", show);
    look(img);
  },
  // Another picture may have taken its place.
  updated: look,
};
