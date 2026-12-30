<script lang="ts">
  /** Veta motora: úseky medzi `**` sú zvýraznené. */
  let { text }: { text: string } = $props()
</script>

{#each text.split('**') as t, i (i)}{#if i % 2}<b>{t}</b>{:else}{t}{/if}{/each}
