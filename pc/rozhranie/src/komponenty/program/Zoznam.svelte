<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import PrazdneMiesto from '../PrazdneMiesto.svelte'
  import Stvorec from '../Stvorec.svelte'
  import Kolko from './Kolko.svelte'
  import { PASY, type VlastnostiTv } from './tv'
  /** Jednoduchý zoznam natesno: čas, názov a stanica, zoradené podľa času. */
  let { m, druh, dni, druhy, vyb, klik, zavri }: VlastnostiTv = $props()
  const stanice = $derived(m.stanice.slice(0, m.strop))
  $effect(() => m.vidno?.(stanice.map((s) => s.id)))
  const vsetko = $derived(stanice.flatMap((s) => m.relacie(s) ?? []).filter((r) => !druh || r.druh === druh).sort((a, b) => a.od - b.od))
  /* Čo už bolo, je až na konci. */
  const useky = $derived([...PASY.slice(1), PASY[0]].filter((p) => p.id !== 'skor' || m.ano.skoncene).map((p) => [p.nazov, vsetko.filter((r) => r.pas === p.id)] as const).filter(([, z]) => z.length))
  const caka = $derived(stanice.some((s) => !m.relacie(s)))
</script>

<div class="rad2">{@render dni()}<span class="volno"></span>{@render druhy()}</div>
<div class="telo posuv" onscroll={zavri} class:znacim={m.rezim} class:farby={m.ano.farby}>
  <Kolko {m} {stanice} />
  {#each useky as [n, z] (n)}
    <section><h2>{n} <span class="cisla">{z.length}</span></h2>
      <div class="mriezka">{#each z as r (r.id)}
        {@const ozn = m.rezim && m.ozn(r)}
        {@const neda = m.rezim ? m.neda(r) : ''}
        {@const h = m.ano.hodnotenie && r.hodnotenie}
        <button data-druh={r.druh ?? ''} class:ozn class:mimo={neda} class:vyb={vyb === r.id} class:bolo={r.bolo} class:videna={m.videna(r)} class:drobna={r.drobna} aria-pressed={m.rezim ? ozn : undefined} title={neda || undefined} onclick={(e) => klik(r, e)}>
          {#if m.rezim}{#if neda}<i class="nic"></i>{:else}<Stvorec {ozn} />{/if}{:else if m.ano.farby}<i class="bod"></i>{/if}
          <time class="cisla">{r.cas}</time><b class="jeden">{r.nazov}</b>
          {#each m.znaky(r).filter((z) => z.trieda !== 'mas') as z (z.text)}<em class={z.trieda} title={z.text}><Ikona meno={z.ikona} v={15} /></em>{/each}
          <span class="st jeden">{r.s.nazov}</span>{#if h}<span class="hod cisla">{h.toLocaleString('sk', { minimumFractionDigits: 1, maximumFractionDigits: 1 })}</span>{/if}
        </button>{/each}</div>
    </section>
  {:else}{#if !caka}<PrazdneMiesto ikona="program" kresba={m.ano.kresby ? 'nic-sa-nenaslo' : undefined} nadpis="Tomuto výberu nič nevyhovuje" text="Vyber iný druh alebo inú skupinu staníc." />{/if}{/each}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .volno { flex: 1; }
  .telo { flex: 1; min-height: 0; padding: 14px 16px 24px; border-radius: 16px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); } section + section { margin-top: 20px; } h2 { margin-bottom: 6px; font-size: 17px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 14px; color: var(--text-3); }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(345px, 1fr)); column-gap: 20px; }
  button { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 8px; border-radius: 8px; border-bottom: 1px solid var(--ciara); font-size: 14.5px; } button:hover { background: var(--plocha-2); } .vyb, .ozn { background: var(--akcent-jemny) !important; }
  time { flex: none; width: 41px; font-weight: 650; color: var(--text-2); } b { flex: 1; font-weight: 650; } .st { flex: none; max-width: 110px; font-size: 13px; color: var(--text-2); } .hod { flex: none; width: 24px; text-align: right; font-size: 13px; font-weight: 650; color: var(--text-2); }
  .bod { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--f); } .nic { flex: none; width: 20px; } .bolo b, .videna b, .drobna b { font-weight: 450; color: var(--text-2); } .drobna .bod { background: var(--ciara-2); } .mimo { opacity: 0.4; cursor: not-allowed; }
  em { flex: none; color: var(--akcent-text); } .poz { color: var(--dobre); }
</style>
