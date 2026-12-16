// Dev preview: answers the console's API calls from ./fixture. Imported first, before the app
// captures window.fetch.
import * as fx from "./fixture";

const now = Math.floor(Date.now() / 1000);
const routes: [RegExp, () => unknown][] = [
  [/^\/consents/, () => ({ consents: fx.consents(now) })],
  [/^\/machines$/, () => ({ machines: fx.machines(now) })],
  [/^\/profiles$/, () => fx.serverProfiles(now)],
  [/^\/sync\/rows/, () => []],
  [/^\/teams$/, () => fx.teams],
  [/^\/teams\/[^/]+$/, () => fx.team(now)],
  [/^\/teams\/[^/]+\/(shares|share-labels)$/, () => []],
];
const realFetch = window.fetch.bind(window);
window.fetch = async (input, init) => {
  const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
  if (!url.pathname.startsWith("/api/v1")) return realFetch(input, init);
  const path = url.pathname.slice("/api/v1".length);
  const hit = routes.find(([re]) => re.test(path));
  return hit ? new Response(JSON.stringify(hit[1]()), { headers: { "Content-Type": "application/json" } }) : new Response(null, { status: 204 });
};

