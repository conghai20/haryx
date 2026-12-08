import { defineConfig } from "astro/config";

// Public address https://haryx.wecoap.com, served by a proxy in front of GitHub Pages:
// haryx.wecoap.com/<path> → conghai20.github.io/haryx/<path>. Pages has no custom domain set (it would
// redirect the proxy's fetches back to the proxy), so the site is built for the proxy's root.
const base = process.env.SITE_BASE ?? "/";

export default defineConfig({
  site: process.env.SITE_URL ?? "https://haryx.wecoap.com",
  base,
  trailingSlash: "ignore",
  // Astro's HTML compressor drops a line break that sits between text and an inline tag, so prose
  // wrapped in the source rendered as "forGemini CLI" or "into<code>…". Keep the whitespace as written.
  compressHTML: false,
  // The user guide was published in Vietnamese at /docs/huong-dan/ in 0.3.8; keep its links working.
  redirects: {
    "/docs/huong-dan": `${base.replace(/\/?$/, "/")}docs/guide/`,
  },
});
