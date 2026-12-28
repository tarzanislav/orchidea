<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../../komponenty/Ikona.svelte'
  import Prazdne from '../../komponenty/Prazdne.svelte'
  import Stvorec from '../../komponenty/Stvorec.svelte'
  import { app } from '../../lib/stav.svelte'
  import { jeOznacena, karta, klik, kluc, neda, oz, vPozriet, videna } from '../../lib/oznacovanie.svelte'
  import { TERAZ, cas, hodnotenieRelacie, type Druh, type Relacia, type Stanica } from '../../lib/udaje'
  /** Jednoduchý zoznam natesno: čas, názov a stanica, zoradené podľa času. */
  let { stlpce, druh, dni, druhy }: { stlpce: Stanica[]; druh: Druh | null; slovo: Record<Druh, string>; dni: Snippet; druhy: Snippet } = $props()
  const vsetko = $derived(stlpce.flatMap((s) => s.program.map((r) => ({ s, r }))).filter(({ r }) => !druh || r.druh === druh).sort((a, b) => a.r.od - b.r.od))
  const CASTI: [string, (r: Relacia) => boolean][] = [['Práve beží', (r) => r.od <= TERAZ && r.do > TERAZ], ['Večer', (r) => r.od > TERAZ && r.od < 1320], ['Neskoro večer', (r) => r.od >= 1320 && r.od < 1440], ['V noci', (r) => r.od >= 1440], ['Skôr dnes', (r) => r.do <= TERAZ]]
  const useky = $derived(CASTI.filter(([n]) => n !== 'Skôr dnes' || app.ano.skoncene).map(([n, p]) => [n, vsetko.filter(({ r }) => p(r))] as const).filter(([, z]) => z.length))
</script>

<div class="rad2">{@render dni()}<span class="volno"></span>{@render druhy()}</div>
<div class="telo posuv" onscroll={() => (karta.r = null)} class:znacim={oz.rezim} class:farby={app.ano.farby}>
  {#each useky as [n, z] (n)}
    <section><h2>{n} <span class="cisla">{z.length}</span></h2>
      <div class="mriezka">{#each z as { s, r } (kluc(s, r))}
        {@const ozn = jeOznacena(s, r)}
        {@const h = app.ano.hodnotenie && hodnotenieRelacie(r)}
        <button data-druh={r.druh} class:ozn class:mimo={oz.rezim && neda(s, r)} class:vyb={karta.r?.r === r} class:bolo={r.do <= TERAZ} class:videna={videna(r)} aria-pressed={oz.rezim ? ozn : undefined} title={oz.rezim ? neda(s, r) || undefined : undefined} onclick={(e) => klik(s, r, e)}>
          {#if oz.rezim}{#if neda(s, r)}<i class="nic"></i>{:else}<Stvorec {ozn} />{/if}{:else if app.ano.farby}<i class="bod"></i>{/if}
          <time class="cisla">{cas(r.od)}</time><b class="jeden">{r.nazov}</b>
          {#if oz.stiahnut.includes(kluc(s, r))}<em title="Na stiahnutie"><Ikona meno="stiahnut" v={15} /></em>{/if}{#if oz.pozriet.includes(kluc(s, r)) || vPozriet(s, r)}<em class="poz" title="Na zhliadnutie"><Ikona meno="oko" v={15} /></em>{/if}
          <span class="st jeden">{s.nazov}</span>{#if h}<span class="hod cisla">{h.toLocaleString('sk', { minimumFractionDigits: 1 })}</span>{/if}
        </button>{/each}</div>
    </section>
  {:else}<Prazdne ikona="program" nadpis="Tomuto výberu nič nevyhovuje" text="Vyber iný druh alebo inú skupinu staníc." />{/each}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .volno { flex: 1; }
  .telo { flex: 1; min-height: 0; padding: 14px 16px 24px; border-radius: 16px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); } section + section { margin-top: 20px; } h2 { margin-bottom: 6px; font-size: 17px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 14px; color: var(--text-3); }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(345px, 1fr)); column-gap: 20px; }
  button { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 8px; border-radius: 8px; border-bottom: 1px solid var(--ciara); font-size: 14.5px; } button:hover { background: var(--plocha-2); } .vyb, .ozn { background: var(--akcent-jemny) !important; }
  time { flex: none; width: 41px; font-weight: 650; color: var(--text-2); } b { flex: 1; font-weight: 650; } .st { flex: none; max-width: 110px; font-size: 13px; color: var(--text-2); } .hod { flex: none; width: 24px; text-align: right; font-size: 13px; font-weight: 650; color: var(--text-2); }
  .bod { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--f); } .nic { flex: none; width: 20px; } .bolo b, .videna b { font-weight: 450; color: var(--text-2); } .mimo { opacity: 0.4; cursor: not-allowed; }
  em { flex: none; color: var(--akcent-text); } .poz { color: var(--dobre); }
</style>
