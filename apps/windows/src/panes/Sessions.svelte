<script lang="ts">
  // AI › Sessions for every provider: Claude's running sessions, then Codex's recent ones.
  import ProviderPage from "../components/ProviderPage.svelte";
  import CodexSessions from "../components/CodexSessions.svelte";
  import ClaudeSessions from "./ClaudeSessions.svelte";
</script>

<ProviderPage filtered bodies={{ claude: ClaudeSessions, codex: CodexSessions }} />
