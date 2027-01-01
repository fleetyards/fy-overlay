// The overlay has no router: the shared files only name its type.
declare module "vue-router" {
  export type RouteLocationRaw = string | object;
}
