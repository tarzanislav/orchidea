<script lang="ts">
  import Kresba from '../Kresba.svelte'
  import PrazdneMiesto from '../PrazdneMiesto.svelte'
  import Vyber from '../Vyber.svelte'
  import { S } from '../../lib/slovnik'
  import Dlazdica from './Dlazdica.svelte'
  import Kolko from './Kolko.svelte'
  import type { RelaciaTv, VlastnostiTv } from './tv'
  /** Celá ponuka rozdelená podľa toho, o čo ide (podľa Večernice). Rovnaký titul je v téme raz, s počtom ďalších vysielaní. */
  let { m, dni, vyb, klik, zavri }: VlastnostiTv = $props()
  let tema = $state('')
  let forma = $state<'' | 'film' | 'serial'>('')
  let krajina = $state<string[]>([])
  let radenie = $state('cas')
  interface T { r: RelaciaTv; pocet: number }
  const stanice = $derived(m.stanice.slice(0, m.strop))
  $effect(() => m.vidno?.(stanice.map((s) => s.id)))
  const skupiny = $derived.by(() => {
    const v = new Map<string, Map<string, T>>(m.temy.map((t) => [t, new Map()]))
    for (const s of stanice) for (const r of m.relacie(s) ?? []) {
      if ((r.bolo && !m.ano.skoncene) || (forma && r.forma !== forma) || (krajina.length && !r.krajiny.some((k) => krajina.includes(k)))) continue
      for (const t of r.temy) {
        if (!v.has(t)) v.set(t, new Map())
        const z = v.get(t)!, je = z.get(r.titul)
        if (!je) z.set(r.titul, { r, pocet: 1 })
        else { je.pocet++; if (je.r.bolo && !r.bolo) je.r = r }
      }
    }
    const zorad = (a: T, b: T) => (radenie === 'hodnotenie' && m.ano.hodnotenie ? (b.r.hodnotenie ?? 0) - (a.r.hodnotenie ?? 0) : +a.r.bolo - +b.r.bolo || a.r.od - b.r.od)
    return [...v].map(([t, z]) => [t, [...z.values()].sort(zorad)] as const).filter(([, z]) => z.length)
  })
  const vybrana = $derived(skupiny.some(([t]) => t === tema) ? tema : '')
  const caka = $derived(stanice.some((s) => !m.relacie(s)))
  const KRESBY: Record<string, string> = { 'Celovečerné filmy': 'film', Komédie: 'komedia', 'Krimi a detektívky': 'krimi', Biografie: 'umenie', 'Umelecké a klubové': 'umenie', Rozprávky: 'rozpravka', 'Pre deti': 'pre-deti', Dokumenty: 'cestopis', 'Ostatné seriály': 'serial', Šport: 'sport', Správy: 'spravy', Zábava: 'zabava' }
  const NAHLAD = 8
</script>

<div class="rad2">
  {@render dni()}<span class="volno"></span>
  <Vyber nazov="Téma" popis={false} vpravo moznosti={[{ id: '', text: 'Všetky témy' }, ...skupiny.map(([t]) => ({ id: t, text: t }))]} vybrane={[vybrana]} zmen={(v) => (tema = v[0]!)} />
  <div class="segment" role="group" aria-label="Filmy alebo seriály">{#each [['', 'Všetko'], ['film', 'Filmy'], ['serial', 'Seriály']] as const as [h, n] (h)}<button aria-pressed={forma === h} onclick={() => (forma = h)}>{n}</button>{/each}</div>
  {#if m.krajiny.length || krajina.length}<Vyber nazov="Krajina pôvodu" viac moznosti={m.krajiny} vybrane={krajina} zmen={(v) => (krajina = v)} />{/if}
  {#if m.ano.hodnotenie}<Vyber nazov="Zoradiť" popis={false} vpravo moznosti={[{ id: 'cas', text: 'Podľa času' }, { id: 'hodnotenie', text: 'Podľa hodnotenia' }]} vybrane={[radenie]} zmen={(v) => (radenie = v[0]!)} />{/if}
</div>
<div class="telo posuv" onscroll={zavri}>
  <Kolko {m} {stanice} />
  {#if !skupiny.length}{#if !caka}<PrazdneMiesto ikona="filter" kresba={m.ano.kresby ? 'nic-sa-nenaslo' : undefined} nadpis="Tomuto výberu nič nevyhovuje" text="Skús inú krajinu alebo iný deň."><button class="tl" onclick={() => { forma = ''; krajina = [] }}>{S.vsetko}</button></PrazdneMiesto>{/if}
  {:else}
    {#each skupiny.filter(([t]) => !vybrana || t === vybrana) as [t, z] (t)}
      <section><div class="nadpis">{#if m.ano.kresby}<Kresba meno={KRESBY[t] ?? ''} v={58} />{/if}<h2>{t} <span class="cisla">{z.length}</span></h2>{#if !vybrana && z.length > NAHLAD}<button class="tl tiche" onclick={() => (tema = t)} aria-label={`${S.vsetko}: ${t}`}>{S.vsetko}</button>{/if}</div>
        <div class="tituly">{#each vybrana ? z : z.slice(0, NAHLAD) as { r, pocet } (r.titul)}<Dlazdica {m} {r} {klik} vyb={vyb === r.id} pod={`${r.kedy} · ${r.s.nazov}${pocet > 1 ? ` a ešte ${pocet - 1}×` : ''}`} />{/each}</div>
      </section>
    {/each}
  {/if}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .rad2 .volno { flex: 1; }
  .telo { flex: 1; min-height: 0; margin: 0 -8px; padding: 2px 8px 24px; } section + section { margin-top: 26px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 16px; color: var(--text-3); }
  .nadpis { display: flex; align-items: center; gap: 12px; min-height: 38px; margin-bottom: 8px; } .nadpis h2 { flex: 1; }
  .tituly { display: grid; grid-template-columns: repeat(auto-fill, minmax(262px, 1fr)); gap: 8px; }
  @media (max-width: 960px) { .rad2 { flex-wrap: wrap; } }
</style>
