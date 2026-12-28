<script lang="ts">
  import { otvorPonuku } from '../lib/ponukaZoznamu.svelte'
  import { app, chod, titulyTematickeho } from '../lib/stav.svelte'
  import type { Tematicky } from '../lib/tematicke'
  import { poctom } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Kresba from './Kresba.svelte'
  import Obraz from './Obraz.svelte'
  /** Tematický zoznam ako karta: nadpis, počet a niekoľko plagátov. Rovnaká na Domove aj v Prehľade Kinovne. */
  let { z }: { z: Tematicky } = $props()
  const t = $derived(titulyTematickeho(z))
</script>

<button class="kz" onclick={() => chod('tematicky', { tematicky: z.id })} oncontextmenu={(e) => otvorPonuku(e, z)}>
  <span class="vrch">{#if app.ano.kresby && z.kresba}<Kresba meno={z.kresba} v={52} />{:else}<i><Ikona meno={z.ikona ?? 'iskra'} v={24} /></i>{/if}<span><b>{z.nazov}</b><small>{poctom(t.length)}</small></span></span>
  {#if app.ano.plagaty}<span class="plagaty">{#each t.slice(0, 3) as x (x.id)}<span><Obraz scena={x.scena} paleta={x.paleta} /></span>{/each}</span>{/if}
</button>

<style>
  .kz { display: flex; flex-direction: column; gap: 12px; padding: 13px; border-radius: 18px; background: var(--plocha); transition: background-color 0.15s; } .kz:hover { background: var(--plocha-2); }
  .vrch { flex: 1; display: flex; align-items: center; gap: 12px; min-height: 52px; } i { display: grid; place-items: center; flex: none; width: 52px; height: 52px; border-radius: 13px; background: var(--akcent-jemny); color: var(--akcent-text); } b, small { display: block; } b { font: 750 16.5px/1.2 var(--pismo-titul); text-wrap: balance; } small { margin-top: 2px; font-size: 13.5px; color: var(--text-2); }
  .plagaty { display: grid; grid-template-columns: repeat(3, 1fr); gap: 7px; } .plagaty span { position: relative; aspect-ratio: 2 / 3; border-radius: 9px; overflow: hidden; }
</style>
