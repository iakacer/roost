<script lang="ts">
  // Until Roost's plugin is in Claude Code, or isn't wanted: what it is for, and the switch.
  import { turn } from "./turn.svelte";
  import { store } from "./store.svelte";
  import { t } from "./i18n.svelte";

  let busy = $state(false);
  const on = $derived(turn.offer.map((h) => h || t("This computer")).join(", "));
  async function turnOn() {
    busy = true;
    try {
      for (const h of turn.offer) await turn.setPlugin(h, true);
    } catch (e) {
      store.error = String(e);
    }
    busy = false;
  }
</script>

{#if turn.offer.length}
  <section class="card offer">
    <h3>{t("Answer Claude from one list")}</h3>
    <p>{t("With Roost's plugin, Claude puts what it needs from you on that list, with answers to pick from. It costs about 700 tokens per conversation, and a short step when Claude leaves you something or finishes work.")}</p>
    <div class="row">
      <button class="btn" disabled={busy} title={t("Adds Roost's plugin to Claude Code on: {list}. Works from each conversation's next start.", { list: on })} onclick={turnOn}>{t("Turn on")}</button>
      <button class="btn ghost" title={t("Settings > General has it later")} onclick={() => turn.decline()}>{t("Not now")}</button>
    </div>
  </section>
{/if}

<style>
  .offer {
    padding: 16px;
    text-align: left;
  }
  p {
    margin: 4px 0 12px;
    color: var(--fg-2);
    text-wrap: pretty;
  }
  .row {
    display: flex;
    gap: 8px;
  }
</style>
