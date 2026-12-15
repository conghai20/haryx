<script lang="ts">
  // AI › Auto-switch for every provider that has one: Claude's loop and rules, Codex's switch,
  // threshold and API keys as overflow, and Antigravity's "Run picks most quota".
  import ProviderPage from "../components/ProviderPage.svelte";
  import ClaudeAutoSwitch from "./ClaudeAutoSwitch.svelte";
  import AntigravityAutoSwitch from "./AntigravityAutoSwitch.svelte";
  import CodexAutoSwitch from "./CodexAutoSwitch.svelte";
  import SwapAutoSwitch from "./SwapAutoSwitch.svelte";
</script>

<ProviderPage bodies={{ claude: ClaudeAutoSwitch, antigravity: AntigravityAutoSwitch, codex: CodexAutoSwitch, grok: SwapAutoSwitch, copilot: SwapAutoSwitch }} />
