// The page of Hive: the door, then the shell with its tabs.
import { createApp } from "vue";

import App from "./App.vue";
import { boot } from "./shell/boot.ts";
import "./shell/theme.css";

createApp(App, { page: boot(window) }).mount("#app");
