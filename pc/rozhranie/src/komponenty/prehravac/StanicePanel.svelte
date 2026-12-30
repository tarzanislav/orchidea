<script lang="ts">
  import Mriezka from '../Mriezka.svelte'
  import LogoStanice from '../program/LogoStanice.svelte'
  import type { PraveTv, StanicaTv } from '../program/tv'
  import { tick } from 'svelte'
  /** Stanice v paneli prehrávača: prepínajú sa bez odchodu z obrazu. Kreslia sa len tie, ktoré vidno. */
  let { stanice, je, prave, vyber, vidno }: { stanice: StanicaTv[]; /** ktorá hrá */ je?: string; prave: (s: StanicaTv) => PraveTv | undefined; vyber: (s: StanicaTv) => void; vidno?: (id: string[]) => void } = $props()
  const VYSKA = 66.36
  let rozsah = $state<[number, number]>([0, 0])
  $effect(() => vidno?.(stanice.slice(...rozsah).map((s) => s.id)))
  /** Zoznam sa otvorí pri stanici, ktorá hrá. */
  function zameraj(n: HTMLElement) {
    const i = stanice.findIndex((s) => s.id === je), p = n.closest<HTMLElement>('.posuv')!
    void tick().then(() => { p.scrollTop = Math.max(0, n.offsetTop + i * VYSKA - p.clientHeight / 2) })
  }
</script>

<div class="stranka" use:zameraj>
  <Mriezka pocet={stanice.length} karta={{ sirka: 9999, vyska: VYSKA, medzera: 0 }} vidno={(od, po) => (rozsah = [od, po])}>
    {#snippet prvok(i: number)}{@const s = stanice[i]}{#if s}{@const p = prave(s)}{@const t = p?.teraz}
      <button class="polozka" class:je={s.id === je} aria-current={s.id === je ? 'true' : undefined} onclick={() => vyber(s)}><LogoStanice {s} v={44} p={15} r={11} /><span><b class="jeden">{s.nazov}</b><small class="jeden">{t ? t.nazov : !p || p.nacitava ? '…' : 'Bez programu'}</small>{#if t}<span class="pas"><i style:width={`${t.cast * 100}%`}></i></span>{/if}</span></button>{/if}{/snippet}
  </Mriezka>
</div>

<style>
  .stranka { padding: 0; } .polozka { display: grid; grid-template-columns: 44px minmax(0, 1fr); gap: 14px; align-items: center; width: 100%; height: 66.36px; padding: 8px 12px; border-radius: 13px; } .polozka:hover { background: var(--plocha-2); } .polozka.je { background: rgb(255 255 255 / 0.2); }
  b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
  .pas { display: block; height: 3px; margin-top: 6px; border-radius: 2px; overflow: hidden; background: rgb(255 255 255 / 0.22); } .pas i { display: block; height: 100%; background: var(--akcent-nad); }
</style>
