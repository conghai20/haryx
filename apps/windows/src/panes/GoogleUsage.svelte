<script lang="ts">
  // AI › Usage with Google picked (macOS GoogleUsagePane): the sign-ins' quota left, then the keys'
  // tokens and estimated cost.
  import AntigravityUsage from "./AntigravityUsage.svelte";
  import GeminiUsage from "./GeminiUsage.svelte";
  import GoogleSection from "../components/GoogleSection.svelte";
</script>

<GoogleSection title="Google sign-ins" detail="Quota left, read from Google.">
  <AntigravityUsage />
</GoogleSection>
<GoogleSection title="API keys and Vertex projects" detail="Tokens and an estimated cost at Google's API prices, from Gemini CLI's sessions.">
  <GeminiUsage />
</GoogleSection>
