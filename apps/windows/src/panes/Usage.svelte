<script lang="ts">
  // AI › Usage for every provider: Claude's usage, Gemini's tokens, Antigravity's quota, Codex's
  // tokens, each under its provider's header.
  import ProviderPage from "../components/ProviderPage.svelte";
  import AntigravityUsage from "./AntigravityUsage.svelte";
  import ClaudeUsage from "./ClaudeUsage.svelte";
  import CodexUsage from "./CodexUsage.svelte";
  import GeminiUsage from "./GeminiUsage.svelte";
  import SwapUsage from "./SwapUsage.svelte";
</script>

<ProviderPage filtered collapsible bodies={{ claude: ClaudeUsage, gemini: GeminiUsage, antigravity: AntigravityUsage, codex: CodexUsage, grok: SwapUsage, copilot: SwapUsage }} />
