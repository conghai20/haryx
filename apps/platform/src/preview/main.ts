// Dev preview (preview.html): the real App over sample data. Sign-in is skipped and every API call
// answers from ./fixture. `?state=locked|signedOut|starting` shows the other screens.
import "./fetch";
import { mount, tick } from "svelte";
import "@fontsource-variable/geist-mono";
import "../assets/albula.css";
import "../app.css";
import App from "../App.svelte";
import { theme as appearance } from "../lib/theme.svelte";
import { auth } from "../lib/auth.svelte";
import { vault } from "../lib/vault.svelte";
import { syncLock } from "../lib/synclock";
import * as fx from "./fixture";

const now = Math.floor(Date.now() / 1000);
const state = new URLSearchParams(location.search).get("state");

const a = auth as unknown as Record<string, unknown>;
a.init = async () => {
  if (state === "starting") return;
  auth.status = state === "signedOut" ? "signedOut" : "signedIn";
  auth.email = "alex@acme.dev";
};
a.token = async () => "preview";

// `?theme=light|dark` pins the appearance for screenshots; otherwise the system picks.
const theme = new URLSearchParams(location.search).get("theme");
if (theme) document.documentElement.classList.toggle("dark", theme === "dark");
else appearance.start();
mount(App, { target: document.getElementById("app")! });

if (state !== "locked") {
  syncLock.status = "unlocked";
  await tick();
  vault.synced = fx.synced(now);
}
