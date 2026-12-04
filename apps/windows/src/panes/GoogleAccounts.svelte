<script lang="ts">
  // AI › Accounts with Google picked (macOS GoogleAccountsPane): both kinds of Google account on one
  // page. Google sign-ins run in Antigravity CLI; API keys and Vertex AI projects run in Gemini CLI,
  // because Antigravity CLI signs in with Google only and has no way to use a key.
  import AntigravityAccounts from "./AntigravityAccounts.svelte";
  import GeminiAccounts from "./GeminiAccounts.svelte";
  import GoogleSection from "../components/GoogleSection.svelte";
</script>

<GoogleSection title="Google sign-ins" detail="Personal Google accounts (Free, Google One AI Pro and Ultra). They run in Antigravity CLI.">
  <AntigravityAccounts />
</GoogleSection>
<GoogleSection title="API keys and Vertex projects" detail="They run in Gemini CLI. The default is the one a plain gemini command uses.">
  <GeminiAccounts />
</GoogleSection>
