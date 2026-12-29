<script module lang="ts">
  export interface UcelTv { id: string; nazov: string; pocet: number; je: boolean; popis: string; prepni: () => void }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import Vyber, { type Moznost } from '../Vyber.svelte'
  import Odporucane from './Odporucane.svelte'
  import Stlpce from './Stlpce.svelte'
  import Temy from './Temy.svelte'
  import Zoznam from './Zoznam.svelte'
  import { DRUHY, type DruhTv, type ModelTv, type RelaciaTv, type VlastnostiTv } from './tv'
  /** Stránka TV program: rovnaká v klikacom návrhu aj v programe, údaje a úkony dostáva zvonka. */
  let { m, zobrazenia, zobrazenie, zmenZobrazenie, skupiny, skupina, zmenSkupinu, zostavit, dni, inyDen, zmenDen, ucely, potvrdit, akcia, prazdne, karta, zavriOkno = () => false }: {
    m: ModelTv; zobrazenia: string[]; zobrazenie: string; zmenZobrazenie: (z: string) => void
    skupiny: Moznost[]; skupina: string; zmenSkupinu: (s: string) => void; zostavit?: () => void
    dni: Moznost[]; /** všetky dni, na ktoré sa dá ísť */ inyDen: Moznost[]; zmenDen: (d: string) => void
    ucely: UcelTv[]; potvrdit: { pocet: number; slovo: string; urob: () => void; zrus: () => void }; akcia?: Snippet
    /** namiesto programu, keď nie je čo ukázať */ prazdne?: Snippet; /** podrobnosti relácie */ karta: Snippet<[RelaciaTv, DOMRect, () => void]>; /** klávesa Esc teraz patrí niečomu inému */ zavriOkno?: () => boolean
  } = $props()
  const ZOBRAZENIA: Record<string, [string, typeof Stlpce | typeof Temy | typeof Zoznam | typeof Odporucane]> = { stlpce: ['Stĺpce', Stlpce], temy: ['Témy', Temy], zoznam: ['Zoznam', Zoznam], odporucane: ['Tipy', Odporucane] }
  const teraz = $derived(zobrazenia.includes(zobrazenie) ? zobrazenie : zobrazenia[0]!)
  const Telo = $derived(ZOBRAZENIA[teraz]![1])
  let druh = $state<DruhTv | null>(null)
  let otvorena = $state.raw<{ r: RelaciaTv; pri: DOMRect } | null>(null)
  /* Otvorená karta ukazuje živý stav relácie. */
  const ziva = $derived(otvorena && (m.relacie(otvorena.r.s)?.find((r) => r.id === otvorena!.r.id) ?? m.zostavy.flatMap((z) => z.relacie).find((x) => x.r.id === otvorena!.r.id)?.r ?? otvorena.r))
  const zavri = () => { otvorena = null }
  const klik = (r: RelaciaTv, e: MouseEvent) => { if (m.rezim) m.oznac(r); else otvorena = otvorena?.r.id === r.id ? null : { r, pri: (e.currentTarget as HTMLElement).getBoundingClientRect() } }
  function klaves(e: KeyboardEvent) {
    if (e.key !== 'Escape' || zavriOkno() || !(m.rezim || otvorena)) return
    ucely.find((u) => u.je)?.prepni()
    zavri()
    e.stopImmediatePropagation()
  }
  const vlastnosti = $derived<VlastnostiTv>({ m, druh, dni: vyberDna, druhy: vyberDruhu, vyb: otvorena?.r.id ?? '', klik, zavri })
</script>

<svelte:window onkeydowncapture={klaves} onresize={zavri} onpointerdown={(e) => { if (otvorena && !(e.target as HTMLElement).closest('.karta, [data-druh]')) zavri() }} />

{#snippet vyberDna()}{#if inyDen.length > dni.length}<Vyber nazov="Iný deň" ikona="archiv" moznosti={inyDen} vybrane={[m.den]} zmen={(v) => zmenDen(v[0]!)} />{/if}<div class="pilulky dni">{#each dni as d (d.id)}<button class="pilulka" aria-pressed={m.den === d.id} onclick={() => zmenDen(d.id)}>{d.text}</button>{/each}</div><div class="denV"><Vyber nazov="Deň" popis={false} moznosti={dni} vybrane={[m.den]} zmen={(v) => zmenDen(v[0]!)} /></div>{/snippet}
{#snippet vyberDruhu()}<Vyber nazov="Druh" popis={false} vpravo moznosti={[{ id: '', text: 'Všetky druhy' }, ...DRUHY.map(([id, text]) => ({ id, text }))]} vybrane={[druh ?? '']} zmen={(v) => (druh = (v[0] || null) as DruhTv | null)} />{/snippet}

<!-- Hore sú len dva riadky ovládania, aby programu ostalo čo najviac miesta. Označené sa potvrdzuje tiež hore, nič nepláva cez program. -->
<div class="stranka">
  <h1 class="skryte">TV program</h1>
  <div class="hlava">
    {#if zobrazenia.length > 1}<div class="segment" role="group" aria-label="Zobrazenie">{#each zobrazenia as id (id)}<button aria-pressed={teraz === id} onclick={() => { zavri(); zmenZobrazenie(id) }}>{ZOBRAZENIA[id]![0]}</button>{/each}</div>{/if}
    <div class="stanice">
      <Vyber nazov="Stanice" moznosti={skupiny} vybrane={[skupina]} zmen={(v) => zmenSkupinu(v[0]!)} />
    {#if zostavit}<button class="tl tiche" onclick={zostavit}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}
    </div>
    <span class="volno"></span>
    {#if potvrdit.pocet}<button class="tl tiche ikona" onclick={potvrdit.zrus} aria-label="Zrušiť označenie" title="Zrušiť označenie"><Ikona meno="x" v={18} /></button><button class="tl hlavne" onclick={potvrdit.urob}><Ikona meno="fajka" v={18} />Potvrdiť {potvrdit.pocet}<span class="dlhe">{potvrdit.slovo}</span></button>{/if}
    {#if ucely.length}<div class="ucely" role="group" aria-label="Označovať relácie">{#each ucely as u (u.id)}<button class="prep" role="switch" aria-checked={u.je} onclick={() => { zavri(); u.prepni() }} title={u.je ? 'Vypnúť označovanie' : u.popis}><i></i>{u.nazov}{#if u.pocet}<em class="cisla">{u.pocet}</em>{/if}</button>{/each}</div>{/if}
    {@render akcia?.()}
  </div>
  {#if prazdne}{@render prazdne()}{:else}{#key `${m.kluc} ${teraz}`}<Telo {...vlastnosti} />{/key}{/if}
</div>

{#if otvorena && ziva}{@render karta(ziva, otvorena.pri, zavri)}{/if}

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 18px !important; }
  .stranka { padding-top: 16px; } .hlava { gap: 8px 10px; margin-bottom: 10px; } .volno { flex: 1; } .dni { flex: none; gap: 4px; } .dni .pilulka { padding: 0 11px; } .stanice { display: flex; gap: 8px; } .denV { display: none; } /* V užšom okne sa skupina vyberá v ľavom paneli, kde je tiež. */
  @media (min-width: 641px) and (max-width: 1430px) { .stanice { display: none; } }
  @media (max-width: 1500px) { .dlhe { display: none; } }
  @media (max-width: 1390px) { .dni { display: none; } .denV { display: block; } }
  .ucely { display: flex; gap: 8px; flex-wrap: wrap; } .prep { position: relative; display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 14px 0 8px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); font-weight: 650; font-size: 14.5px; } .prep:hover { background: var(--plocha-2); }
  .prep i { width: 40px; height: 24px; padding: 3px; border-radius: 12px; background: var(--ciara-2); transition: background-color 0.18s; } .prep i::before { content: ''; display: block; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .prep[aria-checked='true'] { background: var(--akcent-jemny); color: var(--akcent-text); box-shadow: inset 0 0 0 2px var(--akcent); } .prep[aria-checked='true'] i { background: var(--akcent); } .prep[aria-checked='true'] i::before { transform: translateX(16px); }
  .prep em { position: absolute; top: -7px; right: -5px; min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/20px var(--pismo); text-align: center; }
</style>
