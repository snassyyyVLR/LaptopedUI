import { mount } from "svelte";
import App from "./App.svelte";
import { Widget } from "@seelen-ui/lib";
import { monitors } from "libs/ui/svelte/runes/monitors.svelte.ts";

import "@seelen-ui/lib/styles/reset.css";

const root = document.getElementById("root")!;

await Widget.self.init({ autoSizeByContent: root });
await Widget.self.window.setIgnoreCursorEvents(true);
await monitors.init();

mount(App, {
  target: root,
});
