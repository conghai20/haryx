<script lang="ts">
  import SyncGate from "../components/SyncGate.svelte";
  import UsageReport from "../components/UsageReport.svelte";
</script>

<SyncGate>
  {#snippet children(synced)}
    <UsageReport {synced} />
  {/snippet}
</SyncGate>
