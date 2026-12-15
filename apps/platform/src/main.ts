import { mount } from "svelte";
import "@fontsource-variable/geist-mono";
import "./assets/albula.css";
import "./app.css";
import App from "./App.svelte";
import { theme } from "./lib/theme.svelte";

theme.start();
mount(App, { target: document.getElementById("app")! });
