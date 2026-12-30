<script lang="ts">
  import type { Snippet } from 'svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  import Mriezka from '../Mriezka.svelte'
  import LogoStanice from './LogoStanice.svelte'
  import type { StanicaTv } from './tv'
  /** Výsledky hľadania z ľavej ponuky, rozdelené podľa druhu s počtami. Rovnaké v klikacom návrhu aj v programe. */
  let { text, stanice, hraj = true, podStanicou, vidno, otvor, tituly, titul, stav, prazdne }: {
    text: string; /** `null` = tu sa stanice nehľadajú */ stanice: StanicaTv[] | null; /** stanica sa dá hneď prehrať */ hraj?: boolean; podStanicou: (s: StanicaTv) => string; /** ktoré stanice sú na obrazovke */ vidno?: (id: string[]) => void; otvor: (s: StanicaTv) => void
    /** `pocet` je `null`, kým odpoveď nepríde */ tituly: { id: string; nadpis: string; pocet: number | null; vidno?: (od: number, po: number) => void }[]; titul: Snippet<[string, number]>
    /** niečo sa ešte načítava alebo neprišlo */ stav?: Snippet; prazdne: Snippet
  } = $props()
  let druh = $state('')
  const casti = $derived([...(stanice ? [{ id: 'stanice', nadpis: 'Stanice', pocet: stanice.length as number | null }] : []), ...tituly])
  const spolu = $derived(casti.reduce((a, c) => a + (c.pocet ?? 0), 0)), caka = $derived(casti.some((c) => c.pocet === null))
  /* Druh, v ktorom sa už nič nenašlo, neostane vybraný. */
  const vyb = $derived(casti.find((c) => c.id === druh)?.pocet === 0 ? '' : druh)
  const ukaz = (id: string, n: number | null) => !!n && (!vyb || vyb === id)
  /* Medzi všetkými výsledkami je najviac toľko staníc, aby filmy neostali hlboko pod nimi. */
  const NAJVIAC = 12
  const vidStanice = $derived(!stanice || vyb === 'stanice' ? (stanice ?? []) : stanice.slice(0, tituly.some((t) => t.pocet !== 0) ? NAJVIAC : undefined))
  let rozsah = $state<[number, number]>([0, 0])
  $effect(() => vidno?.(ukaz('stanice', stanice?.length ?? 0) ? vidStanice.slice(...rozsah).map((s) => s.id) : []))
  const cislo = (n: number | null) => (n === null ? '…' : n.toLocaleString('sk'))
</script>

<div class="stranka">
  <div class="hlava"><h1>Nájdené pre „{text}“</h1></div>
  {#if !spolu && !caka && !stav}{@render prazdne()}
  {:else}
    <div class="pilulky"><button class="pilulka" aria-pressed={!vyb} onclick={() => (druh = '')}>Všetko <span class="cisla">{cislo(caka && !spolu ? null : spolu)}</span></button>{#each casti as c (c.id)}<button class="pilulka" aria-pressed={vyb === c.id} disabled={!c.pocet} onclick={() => (druh = c.id)}>{c.nadpis} <span class="cisla">{cislo(c.pocet)}</span></button>{/each}</div>
    {#if stanice && ukaz('stanice', stanice.length)}
      <section><div class="nad"><h2>Stanice <span class="cisla">{cislo(stanice.length)}</span></h2>{#if vidStanice.length < stanice.length}<button class="tl tiche" onclick={() => (druh = 'stanice')} aria-label="Stanice, zobraziť všetko">{S.vsetko}</button>{/if}</div>
        <Mriezka pocet={vidStanice.length} karta={{ sirka: 270, vyska: 68, medzera: 10 }} vidno={(od, po) => (rozsah = [od, po])}>
          {#snippet prvok(i: number)}{@const s = vidStanice[i]}{#if s}<button class="st" onclick={() => otvor(s)}><LogoStanice {s} v={46} p={16} r={11} /><span class="t"><b class="jeden">{s.nazov}</b><small class="jeden">{podStanicou(s)}</small></span><Ikona meno={hraj ? 'hrat' : 'program'} v={20} /></button>{/if}{/snippet}
        </Mriezka></section>
    {/if}
    {#each tituly as t (t.id)}{#if ukaz(t.id, t.pocet)}<section><h2>{t.nadpis} <span class="cisla">{cislo(t.pocet)}</span></h2><Mriezka pocet={t.pocet!} vidno={t.vidno}>{#snippet prvok(i: number)}{@render titul(t.id, i)}{/snippet}</Mriezka></section>{/if}{/each}
    {#if stav}<section>{@render stav()}</section>{/if}
  {/if}
</div>

<style>
  section { margin-top: 28px; } h2 { margin-bottom: 12px; } h2 span { margin-left: 4px; font-weight: 550; color: var(--text-3); } .pilulka:disabled { opacity: 0.5; cursor: default; }
  .nad { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; } .nad h2 { margin: 0; } .nad .tl { margin: -6px 0; }
  .st { display: flex; align-items: center; gap: 13px; width: 100%; height: 68px; padding: 11px 16px 11px 11px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .st:hover { background: var(--plocha-2); } .t { flex: 1; min-width: 0; }
  b, small { display: block; } b { color: var(--text); font-weight: 680; } small { font-size: 13.5px; }
</style>
