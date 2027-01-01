import { existsSync } from "node:fs";
import { dirname, isAbsolute, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import AutoImport from "unplugin-auto-import/vite";
import { defineConfig, type Plugin } from "vite";
import vue from "@vitejs/plugin-vue";
import templateCompilerOptions from "@tresjs/core/template-compiler-options";

const home = dirname(fileURLToPath(import.meta.url));
const WEB = resolve(home, "src/web");
const ADAPTERS = resolve(home, "src/web-adapters");
const inside = (dir: string, path: string) => !/^\.\.|:/.test(relative(dir, path));
const ENDINGS = ["", ".ts", "/index.ts"];

/**
 * Files copied from the web app (src/web) import each other as they do there, "@/…" from its root.
 * What isn't copied is written anew at the same path in src/web-adapters: see its README.md.
 */
const webApp = (): Plugin => ({
  name: "web-app",
  enforce: "pre",
  resolveId(id, from) {
    const [path, query] = id.split("?");
    const importer = from?.split("?")[0];
    const root = importer && [WEB, ADAPTERS].find((dir) => inside(dir, importer));
    let name: string;
    // "@" is an alias too, for the style sheets, which plugins don't see.
    if (isAbsolute(path) && inside(WEB, path)) name = relative(WEB, path);
    else if (root && path.startsWith(".")) name = relative(root, resolve(dirname(importer!), path));
    else return null;
    const file = [WEB, ADAPTERS].flatMap((dir) => ENDINGS.map((ending) => resolve(dir, name) + ending)).find((f) => /\.\w+$/.test(f) && existsSync(f));
    return file ? file.replaceAll("\\", "/") + (query ? `?${query}` : "") : null;
  },
});

export default defineConfig({
  plugins: [
    webApp(),
    vue(templateCompilerOptions),
    // The web app's files don't import Vue's own functions. Ours do.
    AutoImport({ imports: ["vue"], include: [/src[\\/]web(-adapters)?[\\/]/], dts: "src/web-adapters/auto-imports.d.ts" }),
  ],
  resolve: { alias: [{ find: /^@\//, replacement: `${WEB.replaceAll("\\", "/")}/` }] },
  css: {
    preprocessorOptions: {
      scss: {
        // Its variables, as its own build adds them to every file.
        additionalData: `@use "sass:color"; @import "${WEB.replaceAll("\\", "/")}/stylesheets/variables.scss";`,
        silenceDeprecations: ["import", "global-builtin", "color-functions"],
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1430,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/.cache/**", "**/dist-data/**"] },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: { target: "es2022" },
});
