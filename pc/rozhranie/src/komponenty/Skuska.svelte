<script lang="ts">
  import { app, type Rozlozenie } from '../lib/stav.svelte'
  const moznosti: [Rozlozenie, string][] = [[1, 'Karty navrchu'], [2, 'Pás vľavo'], [3, 'Jeden panel']]
</script>

<!-- Nie je súčasťou programu: len na porovnanie rozložení v klikacom návrhu. -->
<aside aria-label="Skúšobný prepínač rozloženia">
  <span>Skúška, v programe tento pruh nebude. Ako prepínať moduly?</span>
  {#each moznosti as [r, t] (r)}<button aria-pressed={app.rozlozenie === r} onclick={() => (app.rozlozenie = r)}>{r}. {t}</button>{/each}
</aside>

<style>
  aside { display: flex; align-items: center; justify-content: center; gap: 6px; height: 38px; padding: 0 16px; background: #f5bd4f; color: oklch(20% 0.04 80); font-size: 14px; }
  span { margin-right: 10px; font-weight: 550; }
  button { height: 28px; padding: 0 13px; border-radius: 8px; font-weight: 650; white-space: nowrap; }
  button:hover { background: rgb(0 0 0 / 0.1); }
  button[aria-pressed='true'] { background: oklch(20% 0.04 80); color: #fff; }
  @media (max-width: 860px) { span { display: none; } }
  @media (max-width: 640px) { aside { display: none; } }
</style>
