<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import type { Nalez, OtvorNalez } from './pocitac'
  /** Riadky do Nastavení: čo kontrola našla a tlačidlo na novú kontrolu. Vzhľad riadka dáva stránka. */
  let { nalezy, bezi, znova, otvor }: { nalezy: Nalez[]; bezi: boolean; znova: () => void; otvor: OtvorNalez } = $props()
</script>

<div class="riadok"><span><b class:dobre={!nalezy.length && !bezi}>{#if !nalezy.length && !bezi}<Ikona meno="fajka" v={18} />{/if}{bezi ? 'Kontrolujem …' : nalezy.length ? nalezy.length === 1 ? 'Jedna vec môže kaziť prehrávanie' : `${nalezy.length} ${nalezy.length < 5 ? 'veci môžu' : 'vecí môže'} kaziť prehrávanie` : 'Všetko potrebné je v poriadku'}</b><small>Grafická karta, zvuk a obrazovka. Program sa len pozrie, nič nemení ani neposiela.</small></span><button class="tl" onclick={znova} disabled={bezi}><Ikona meno="znova" v={18} />Skontrolovať znova</button></div>
{#each nalezy as n (n.id)}<div class="riadok"><span><b>{n.nadpis}</b><small>{n.veta}</small></span>{#if n.tlacidlo || n.inak}<div class="dve">{#if n.tlacidlo}<button class="tl" onclick={() => otvor(n, false)}>{n.tlacidlo}</button>{/if}{#if n.inak}<button class="tl tiche" onclick={() => otvor(n, true)}>{n.inak}</button>{/if}</div>{/if}</div>{/each}

<style>
  .riadok { display: flex; align-items: center; gap: 14px 28px; min-height: 68px; padding: 12px 0; border-bottom: 1px solid var(--ciara); } .riadok > span { flex: 1; } b { display: flex; align-items: center; gap: 8px; font-weight: 650; } .dobre { color: var(--dobre); } small { display: block; margin-top: 2px; font-size: 13.5px; color: var(--text-3); max-width: 74ch; }
  .dve { display: flex; flex-direction: column; align-items: stretch; gap: 6px; } .tl:disabled { opacity: 0.5; }
  @media (max-width: 640px) { .riadok { flex-wrap: wrap; } .riadok > span { flex-basis: 100%; } }
</style>
