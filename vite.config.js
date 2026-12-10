import { defineConfig } from "vite";
import { resolve } from "node:path";

// Base path the site is served under. GitHub Pages project sites live at
// https://<owner>.github.io/<Repo>/, so the default is "/<Repo>/". Once the
// site moves to its own hostname (public/CNAME + DNS), set the repository
// variable BASE_PATH to "/" instead of editing this file — the deploy
// workflow passes it through.
export default defineConfig({
  base: process.env.BASE_PATH || "/kabl/",
  build: {
    // Second page, built to dist/win-plugins/index.html. A missing file fails the build.
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, "index.html"),
        winPlugins: resolve(import.meta.dirname, "win-plugins/index.html"),
      },
    },
  },
});
