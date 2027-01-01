<script setup lang="ts">
// Inside the map's canvas: the way of a jump and to the marker guided to. They
// hang in the group the web app's scene keeps everything in, which it moves
// along with the view so that nothing trembles far from the star.
import { onUnmounted, watch } from "vue";
import { useLoop, useTres } from "@tresjs/core";
import { Group, Points, type Object3D } from "three";
import { Line2 } from "three/examples/jsm/lines/Line2.js";
import { LineGeometry } from "three/examples/jsm/lines/LineGeometry.js";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import type { StarmapVector } from "@/frontend/components/Starmap/layout";

export interface Line {
  from: StarmapVector;
  to: StarmapVector;
  color: string;
}
const props = defineProps<{ lines: Line[] }>();

const { scene } = useTres();
const { onBeforeRender } = useLoop();

const group = new Group();
group.renderOrder = 2;

function clear() {
  for (const line of group.children as Line2[]) {
    line.geometry.dispose();
    line.material.dispose();
  }
  group.clear();
}
watch(
  () => JSON.stringify(props.lines),
  () => {
    clear();
    for (const { from, to, color } of props.lines) {
      // From its own start, so the numbers stay small.
      const line = new Line2(
        new LineGeometry().setPositions([0, 0, 0, ...to.map((v, i) => v - from[i])]),
        new LineMaterial({ color, linewidth: 2, transparent: true, opacity: 0.85, depthTest: false }),
      );
      line.position.set(...from);
      line.renderOrder = 2;
      group.add(line);
    }
  },
  { immediate: true },
);

// The other group is the star field.
const isWorld = (o: Object3D) => o instanceof Group && o !== group && !o.children.some((c) => c instanceof Points);
const { off } = onBeforeRender(() => {
  if (group.parent?.parent) return;
  scene.value.children.find(isWorld)?.add(group);
});
onUnmounted(() => {
  off();
  group.removeFromParent();
  clear();
});
</script>

<template>
  <slot />
</template>
