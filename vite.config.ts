import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "chrome111",
    rollupOptions: { input: ["index.html", "overlay.html"] },
  },
});
