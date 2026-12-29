<script lang="ts">
  /** Skok na písmeno pri zozname zoradenom podľa názvu. */
  let { pismena, skoc }: { pismena: string[]; skoc: (p: string, i: number) => void } = $props()
</script>

<nav class="pismena" aria-label="Skok na písmeno">{#each pismena as p, i (p)}<button onclick={() => skoc(p, i)}>{p}</button>{/each}</nav>

<style>
  .pismena { position: fixed; right: 12px; top: 50%; transform: translateY(-50%); display: grid; padding: 6px 4px; border-radius: 16px; background: var(--panel); box-shadow: 0 0 0 1px var(--ciara); } .pismena button { width: 28px; height: clamp(18px, 2.8vh, 24px); text-align: center; border-radius: 8px; font-size: 13px; font-weight: 700; color: var(--text-2); } .pismena button:hover { background: var(--akcent-jemny); color: var(--akcent-text); }
  @media (max-width: 640px) { .pismena { display: none; } }
</style>
