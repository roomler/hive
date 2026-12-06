import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

// `npm run build` writes the web UI to ui/dist. Embedding it into the binary arrives with the web shell.
export default defineConfig({
  plugins: [vue()],
});
