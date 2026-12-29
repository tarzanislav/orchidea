<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona, { type MenoIkony } from '../Ikona.svelte'
  import Mriezka from '../Mriezka.svelte'
  import LogoStanice from './LogoStanice.svelte'
  import type { StanicaTv } from './tv'
  /** Obľúbené a História v Televízii: stanice, filmy a seriály na jednej stránke. Rovnaká v klikacom návrhu aj v programe. */
  let { nadpis, vymazat, nadpisStanic, stanice, zostavit, bezi, vidno, otvor, ikona = 'hrat', tituly, titul, stav, prazdne }: {
    nadpis: string; vymazat?: () => void; nadpisStanic: string; stanice: StanicaTv[]; zostavit?: () => void
    /** čo na stanici práve beží */ bezi: (s: StanicaTv) => string; /** ktoré stanice sú na obrazovke */ vidno?: (id: string[]) => void; /** čo urobí klik na stanicu */ otvor: (s: StanicaTv) => void; ikona?: MenoIkony
    tituly: { id: string; nadpis: string; pocet: number; vidno?: (od: number, po: number) => void }[]; titul: Snippet<[string, number]>
    /** filmy a seriály sa ešte načítavajú alebo neprišli */ stav?: Snippet; prazdne: Snippet
  } = $props()
  const nic = $derived(!stanice.length && !tituly.some((t) => t.pocet) && !stav)
  let rozsah = $state<[number, number]>([0, 0])
  $effect(() => vidno?.(stanice.slice(...rozsah).map((s) => s.id)))
</script>

<div class="stranka">
  <div class="hlava"><h1>{nadpis}</h1><span class="volno"></span>{#if vymazat && !nic}<button class="tl" onclick={vymazat}>Vymazať históriu</button>{/if}</div>
  {#if nic}{@render prazdne()}{/if}
  {#if stanice.length}
    <section>
      <div class="nad"><h2>{nadpisStanic}</h2>{#if zostavit}<button class="tl tiche" onclick={zostavit}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}</div>
      <Mriezka pocet={stanice.length} karta={{ sirka: 250, vyska: 68, medzera: 10 }} vidno={(od, po) => (rozsah = [od, po])}>
        {#snippet prvok(i: number)}{@const s = stanice[i]}{#if s}<button class="st" onclick={() => otvor(s)}><LogoStanice {s} v={46} p={16} r={11} /><span class="t"><b class="jeden">{s.nazov}</b><small class="jeden">{bezi(s)}</small></span><Ikona meno={ikona} v={20} /></button>{/if}{/snippet}
      </Mriezka>
    </section>
  {/if}
  {#each tituly as t (t.id)}{#if t.pocet}<section><h2>{t.nadpis}</h2><Mriezka pocet={t.pocet} vidno={t.vidno}>{#snippet prvok(i: number)}{@render titul(t.id, i)}{/snippet}</Mriezka></section>{/if}{/each}
  {#if stav}<section>{@render stav()}</section>{/if}
</div>

<style>
  .nad { display: flex; align-items: center; justify-content: space-between; min-height: 38px; margin-bottom: 8px; } .nad h2 { margin: 0; }
  section + section { margin-top: 32px; } h2 { margin-bottom: 12px; }
  .st { display: flex; align-items: center; gap: 13px; width: 100%; height: 68px; padding: 11px 16px 11px 11px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .st:hover { background: var(--plocha-2); } .t { flex: 1; min-width: 0; }
  b, small { display: block; } b { color: var(--text); font-weight: 680; } small { font-size: 13.5px; }
</style>
