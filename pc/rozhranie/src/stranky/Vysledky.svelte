<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { dniArchivu } from '../lib/slovnik'
  import { app, cisty, hladaj, hrajStanicu, modul } from '../lib/stav.svelte'
  import { podrobnosti, stanice, teraz, tituly, vZdroji } from '../lib/udaje'
  /** Výsledky hľadania z ľavej ponuky, rozdelené podľa druhu s počtami. */
  const tv = $derived(modul() === 'tv')
  const q = $derived(cisty(app.hladane.trim()))
  let druh = $state('Všetko')
  const st = $derived(tv ? stanice.filter((s) => cisty(`${s.cislo} ${s.nazov}`).includes(q)).concat(stanice.filter((s) => !cisty(`${s.cislo} ${s.nazov}`).includes(q) && cisty(teraz(s)?.nazov ?? '').includes(q))) : [])
  const tt = $derived(tituly.filter((t) => vZdroji(t, tv ? 'IPTV' : 'Kinovna') && cisty(`${t.nazov} ${podrobnosti(t).original}`).includes(q)))
  const filmy = $derived(tt.filter((t) => t.druh === 'film')), serialy = $derived(tt.filter((t) => t.druh === 'serial'))
  const karty = $derived<[string, number][]>([['Všetko', st.length + tt.length], ...(tv ? [['Stanice', st.length] as [string, number]] : []), ['Filmy', filmy.length], ['Seriály', serialy.length]])
  const vidno = (d: string, n: number) => n > 0 && (druh === 'Všetko' || druh === d)
  $effect(() => { if (druh !== 'Všetko' && !karty.find(([d]) => d === druh)?.[1]) druh = 'Všetko' })
</script>

<div class="stranka">
  <div class="hlava"><h1>Nájdené pre „{app.hladane.trim()}“</h1></div>
  {#if !karty[0]![1]}<Prazdne ikona="hladat" nadpis="Nič sa nenašlo" text={tv ? 'Takú stanicu, film ani seriál v televízii nemáš. Hľadanie hore prejde aj Kinovnu a hudbu.' : 'Taký film ani seriál v Kinovni nie je. Hľadanie hore prejde aj televíziu a hudbu.'}><button class="tl" onclick={() => hladaj('')}>Zmazať hľadanie</button></Prazdne>
  {:else}
    <div class="pilulky">{#each karty as [d, n] (d)}<button class="pilulka" aria-pressed={druh === d} disabled={!n} onclick={() => (druh = d)}>{d} <span class="cisla">{n}</span></button>{/each}</div>
    {#if vidno('Stanice', st.length)}<section><h2>Stanice <span class="cisla">{st.length}</span></h2><div class="st">{#each st as s (s.id)}<button onclick={() => hrajStanicu(s)}><span class="logo" style:background={s.farba}>{s.skratka}</span><span><b class="jeden">{s.nazov}</b><small class="jeden">{teraz(s)?.nazov ?? 'Bez programu'} · {s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}</small></span><Ikona meno="hrat" v={20} /></button>{/each}</div></section>{/if}
    {#each [['Filmy', filmy], ['Seriály', serialy]] as const as [n, z] (n)}{#if vidno(n, z.length)}<section><h2>{n} <span class="cisla">{z.length}</span></h2><div class="mriezka">{#each z as t (t.id)}<Plagat {t} />{/each}</div></section>{/if}{/each}
  {/if}
</div>

<style>
  section { margin-top: 28px; } h2 { margin-bottom: 12px; } h2 span { margin-left: 4px; font-weight: 550; color: var(--text-3); } .pilulka:disabled { opacity: 0.5; cursor: default; }
  .st { display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 10px; } .st button { display: flex; align-items: center; gap: 13px; padding: 11px 16px 11px 11px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .st button:hover { background: var(--plocha-2); } .st button > span:nth-child(2) { flex: 1; }
  .logo { flex: none; display: grid; place-items: center; width: 46px; height: 46px; border-radius: 11px; color: #fff; font: 850 16px var(--pismo-titul); } b, small { display: block; } b { color: var(--text); font-weight: 680; } small { font-size: 13.5px; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; }
</style>
