<script lang="ts">
  // Asks for the name the team's admins will see, then joins (POST /teams/join). Used by the join
  // landing page and by an email invite accepted from the Team section.
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import CommandField from "./CommandField.svelte";
  import { api } from "../lib/auth.svelte";
  import { validateName } from "../lib/machines";
  import { createTeamsApi, errorCode, teamErrorMessage, type JoinResult, type JoinTarget } from "../lib/teams";

  let {
    target,
    onJoined,
    onCancel,
    submitLabel = "Ask to join",
  }: { target: JoinTarget; onJoined: (r: JoinResult) => void; onCancel?: () => void; submitLabel?: string } = $props();

  const teams = createTeamsApi(api);
  const uid = $props.id();
  let label = $state("");
  let error = $state("");
  let noRecipient = $state(false);
  let busy = $state(false);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const v = validateName(label);
    if (!v.ok) { error = v.error; return; }
    busy = true;
    error = "";
    noRecipient = false;
    try {
      onJoined(await teams.join(target, v.name));
    } catch (err) {
      noRecipient = errorCode(err) === "no_recipient";
      error = teamErrorMessage(err, "Could not join. Try again.");
    } finally {
      busy = false;
    }
  }
</script>

<form class="grid max-w-xl gap-3" onsubmit={submit}>
  <label for="{uid}-label" class="text-sm font-medium">Your name in the team</label>
  <p id="{uid}-hint" class="text-ink-3 -mt-2 text-sm">The admins see this name next to your fingerprint when they approve you.</p>
  <div class="flex flex-wrap gap-2">
    <Input id="{uid}-label" type="text" class="max-w-xs" bind:value={label} maxlength={64} autocomplete="nickname" aria-describedby="{uid}-hint" aria-invalid={error && !noRecipient ? "true" : undefined} />
    <Button type="submit" disabled={busy}>{busy ? "Joining…" : submitLabel}</Button>
    {#if onCancel}<Button variant="ghost" onclick={onCancel} disabled={busy}>Cancel</Button>{/if}
  </div>
  {#if error}<p class="text-red-text text-sm" role="alert">{error}</p>{/if}
  {#if noRecipient}
    <p class="text-ink-2 text-sm">Or from a terminal on that Mac or PC:</p>
    <CommandField command="haryx sync unlock" />
  {/if}
</form>
