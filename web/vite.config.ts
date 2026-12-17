import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

function stripCssLicenseComments(): Plugin {
  return {
    name: "strip-css-license-comments",
    enforce: "post",
    generateBundle(_, bundle) {
      for (const item of Object.values(bundle)) {
        if (item.type === "asset" && item.fileName.endsWith(".css") && typeof item.source === "string") {
          item.source = item.source.replace(/\/\*[\s\S]*?\*\//g, "");
        }
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), stripCssLicenseComments()],
  server: {
    port: 5174,
    proxy: {
      "/api": "http://127.0.0.1:18840",
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rollupOptions: {
      output: {
        entryFileNames: "assets/app.js",
        chunkFileNames: "assets/[name].js",
        assetFileNames: "assets/[name][extname]",
      },
    },
  },
});
