<script lang="ts">
  import type { Snippet } from 'svelte'
  import Kresba from '../../komponenty/Kresba.svelte'
  import Ikona from '../../komponenty/Ikona.svelte'
  import Prazdne from '../../komponenty/Prazdne.svelte'
  import Stvorec from '../../komponenty/Stvorec.svelte'
  import Vyber from '../../komponenty/Vyber.svelte'
  import { S } from '../../lib/slovnik'
  import { app } from '../../lib/stav.svelte'
  import { jeOznacena, karta, klik, kluc, neda, oz, vPozriet, videna } from '../../lib/oznacovanie.svelte'
  import { TEMY, TERAZ, cas, hodnotenieRelacie, krajinaRelacie, temyRelacie, titulRelacie, type Druh, type Relacia, type Stanica } from '../../lib/udaje'
  /** Celá ponuka rozdelená podľa toho, o čo ide (podľa Večernice). Rovnaký titul je v téme raz, s počtom ďalších vysielaní. */
  let { stlpce, dni }: { stlpce: Stanica[]; druh: Druh | null; slovo: Record<Druh, string>; dni: Snippet; druhy: Snippet } = $props()
  let tema = $state('')
  let forma = $state<'' | 'film' | 'serial'>('')
  let krajina = $state<string[]>([])
  let radenie = $state('cas')
  interface T { s: Stanica; r: Relacia; pocet: number }
  const skupiny = $derived.by(() => {
    const v = new Map<string, Map<string, T>>(TEMY.map((t) => [t, new Map()]))
    for (const s of stlpce) for (const r of s.program) {
      if ((r.do <= TERAZ && !app.ano.skoncene) || (forma && r.druh !== forma) || (krajina.length && !krajina.includes(krajinaRelacie(r)))) continue
      for (const t of temyRelacie(r)) {
        const m = v.get(t)!, k = titulRelacie(r), je = m.get(k)
        if (!je) m.set(k, { s, r, pocet: 1 })
        else { je.pocet++; if (je.r.do <= TERAZ && r.do > TERAZ) Object.assign(je, { s, r }) }
      }
    }
    const zorad = (a: T, b: T) => (radenie === 'hodnotenie' && app.ano.hodnotenie ? (hodnotenieRelacie(b.r) ?? 0) - (hodnotenieRelacie(a.r) ?? 0) : +(a.r.do <= TERAZ) - +(b.r.do <= TERAZ) || a.r.od - b.r.od)
    return [...v].map(([t, m]) => [t, [...m.values()].sort(zorad)] as const).filter(([, z]) => z.length)
  })
  const vybrana = $derived(skupiny.some(([t]) => t === tema) ? tema : '')
  const KRESBY: Record<string, string> = { 'Celovečerné filmy': 'film', Komédie: 'komedia', 'Krimi a detektívky': 'krimi', 'Umelecké a klubové': 'umenie', Rozprávky: 'rozpravka', 'Pre deti': 'pre-deti', Dokumenty: 'cestopis', 'Ostatné seriály': 'serial', Šport: 'sport', Správy: 'spravy', Zábava: 'zabava' }
  const NAHLAD = 8
  const kedy = (r: Relacia) => (r.od <= TERAZ && r.do > TERAZ ? `beží do ${cas(r.do)}` : r.do <= TERAZ ? `bolo ${cas(r.od)}` : `dnes ${cas(r.od)}`)
</script>

<div class="rad2">
  {@render dni()}<span class="volno"></span>
  <Vyber nazov="Téma" popis={false} vpravo moznosti={[{ id: '', text: 'Všetky témy' }, ...skupiny.map(([t]) => ({ id: t, text: t }))]} vybrane={[vybrana]} zmen={(v) => (tema = v[0]!)} />
  <div class="segment" role="group" aria-label="Filmy alebo seriály">{#each [['', 'Všetko'], ['film', 'Filmy'], ['serial', 'Seriály']] as const as [h, n] (h)}<button aria-pressed={forma === h} onclick={() => (forma = h)}>{n}</button>{/each}</div>
  <Vyber nazov="Krajina pôvodu" viac moznosti={['Slovensko', 'Česko', 'Francúzsko', 'Nórsko', 'Japonsko', 'Spojené štáty']} vybrane={krajina} zmen={(v) => (krajina = v)} />
  {#if app.ano.hodnotenie}<Vyber nazov="Zoradiť" popis={false} vpravo moznosti={[{ id: 'cas', text: 'Podľa času' }, { id: 'hodnotenie', text: 'Podľa hodnotenia' }]} vybrane={[radenie]} zmen={(v) => (radenie = v[0]!)} />{/if}
</div>
<div class="telo posuv" onscroll={() => (karta.r = null)} class:znacim={oz.rezim} class:farby={app.ano.farby}>
  {#if !skupiny.length}<Prazdne ikona="filter" nadpis="Tomuto výberu nič nevyhovuje" text="Skús inú krajinu alebo iný deň."><button class="tl" onclick={() => { forma = ''; krajina = [] }}>{S.vsetko}</button></Prazdne>
  {:else}
    {#each skupiny.filter(([t]) => !vybrana || t === vybrana) as [t, z] (t)}
      <section><div class="nadpis">{#if app.ano.kresby}<Kresba meno={KRESBY[t] ?? ''} v={58} />{/if}<h2>{t} <span class="cisla">{z.length}</span></h2>{#if !vybrana && z.length > NAHLAD}<button class="tl tiche" onclick={() => (tema = t)} aria-label={`${S.vsetko}: ${t}`}>{S.vsetko}</button>{/if}</div>
        <div class="tituly">{#each vybrana ? z : z.slice(0, NAHLAD) as { s, r, pocet } (titulRelacie(r))}
          {@const ozn = jeOznacena(s, r)}
          {@const h = app.ano.hodnotenie && hodnotenieRelacie(r)}
          <button class="titul" data-druh={r.druh} class:ozn class:mimo={oz.rezim && neda(s, r)} class:vyb={karta.r?.r === r} class:bolo={r.do <= TERAZ} class:videna={videna(r)} aria-pressed={oz.rezim ? ozn : undefined} title={oz.rezim ? neda(s, r) || undefined : undefined} onclick={(e) => klik(s, r, e)}>
            <span class="logo" style:background={s.farba}>{s.skratka}</span>
            <span class="t"><b class="jeden">{r.nazov}</b><small class="jeden cisla">{kedy(r)} · {s.nazov}{pocet > 1 ? ` a ešte ${pocet - 1}×` : ''}</small>
              {#if oz.stiahnut.includes(kluc(s, r))}<em><Ikona meno="stiahnut" v={14} />na stiahnutie</em>{/if}{#if oz.pozriet.includes(kluc(s, r)) || vPozriet(s, r)}<em class="poz"><Ikona meno="oko" v={14} />na zhliadnutie</em>{/if}</span>
            {#if oz.rezim}{#if !neda(s, r)}<Stvorec {ozn} />{/if}{:else if h}<span class="hod cisla">{h.toLocaleString('sk', { minimumFractionDigits: 1 })}</span>{/if}
          </button>{/each}</div>
      </section>
    {/each}
  {/if}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .rad2 .volno { flex: 1; }
  .telo { flex: 1; min-height: 0; margin: 0 -8px; padding: 2px 8px 24px; } section + section { margin-top: 26px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 16px; color: var(--text-3); }
  .nadpis { display: flex; align-items: center; gap: 12px; min-height: 38px; margin-bottom: 8px; } .nadpis h2 { flex: 1; }
  .tituly { display: grid; grid-template-columns: repeat(auto-fill, minmax(262px, 1fr)); gap: 8px; }
  .titul { display: flex; align-items: center; gap: 12px; padding: 10px 13px 10px 11px; border-radius: 13px; background: var(--plocha); transition: background-color 0.15s; } .farby .titul { box-shadow: inset 3px 0 0 var(--f); } .titul:hover { background: var(--plocha-2); } .titul.vyb { box-shadow: inset 0 0 0 2px var(--akcent); }
  .logo { flex: none; display: grid; place-items: center; width: 36px; height: 36px; border-radius: 9px; color: #fff; font: 850 13px var(--pismo-titul); } .t { flex: 1; } b, small { display: block; } b { font-weight: 700; } small { font-size: 13px; color: var(--text-2); } .hod { font-weight: 700; font-size: 14px; color: var(--text-2); }
  .bolo b, .videna b { font-weight: 500; color: var(--text-2); }
  .znacim .titul { box-shadow: inset 0 0 0 1px var(--ciara-2); } .znacim .titul.ozn { box-shadow: inset 0 0 0 2px var(--akcent); background: var(--akcent-jemny); } .mimo { opacity: 0.35; cursor: not-allowed; }
  em { display: flex; align-items: center; gap: 5px; margin-top: 3px; font-style: normal; font-weight: 650; font-size: 13px; color: var(--akcent-text); } .poz { color: var(--dobre); }
</style>
