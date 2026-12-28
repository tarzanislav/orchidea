<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { chod, hrajStanicu, app, oznam, staniceSkupiny } from '../lib/stav.svelte'
  import { stanice, teraz, tituly, vZdroji } from '../lib/udaje'
  /** Obľúbené a História v Televízii: stanice, filmy a seriály na jednej stránke. */
  let { co }: { co: 'tvoblubene' | 'tvhistoria' } = $props()
  const obl = $derived(co === 'tvoblubene')
  let historia = $state(true)
  const st = $derived(obl ? staniceSkupiny('Môj program') : historia ? ['luna', 'fatra', 'orbis', 'arena', 'x24', 'dunaj'].flatMap((id) => stanice.filter((s) => s.id === id)) : [])
  const tt = $derived(tituly.filter((t) => vZdroji(t, 'IPTV') && (obl ? app.oblubeneTituly.includes(t.id) : historia && (t.priebeh || app.pozrete.includes(t.id)))))
  const filmy = $derived(tt.filter((t) => t.druh === 'film')), serialy = $derived(tt.filter((t) => t.druh === 'serial'))
</script>

<div class="stranka">
  <div class="hlava"><h1>{obl ? 'Obľúbené' : 'História'}</h1><span class="volno"></span>{#if !obl && historia}<button class="tl" onclick={() => { historia = false; oznam('História je vymazaná') }}>Vymazať históriu</button>{/if}</div>
  {#if !st.length && !tt.length}<Prazdne ikona={obl ? 'hviezda' : 'archiv'} kresba={obl ? 'prazdny-stol' : 'stary-den-sa-nenasiel'} nadpis={obl ? 'Obľúbené zatiaľ nemáš' : 'Zatiaľ si nič nesledoval'} text={obl ? 'Klikni na hviezdičku pri stanici, filme alebo seriáli.' : 'Stanice, filmy a seriály, ktoré prehráš, sa ukážu tu.'}><button class="tl" onclick={() => chod('ziva')}>Živá TV</button></Prazdne>{/if}
  {#if st.length}<section><div class="nad"><h2>{obl ? 'Môj program' : 'Stanice'}</h2>{#if obl}<button class="tl tiche" onclick={() => chod('mojprogram')}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}</div><div class="st">{#each st as s (s.id)}<button onclick={() => hrajStanicu(s)}><span class="logo" style:background={s.farba}>{s.skratka}</span><span><b class="jeden">{s.nazov}</b><small class="jeden">{teraz(s)?.nazov ?? 'Bez programu'}</small></span><Ikona meno="hrat" v={20} /></button>{/each}</div></section>{/if}
  {#each [['Filmy', filmy], ['Seriály', serialy]] as const as [n, z] (n)}{#if z.length}<section><h2>{n}</h2><div class="mriezka">{#each z as t (t.id)}<Plagat {t} />{/each}</div></section>{/if}{/each}
</div>

<style>
  .nad { display: flex; align-items: center; justify-content: space-between; min-height: 38px; margin-bottom: 8px; } .nad h2 { margin: 0; }
  section + section { margin-top: 32px; } h2 { margin-bottom: 12px; }
  .st { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 10px; } .st button { display: flex; align-items: center; gap: 13px; padding: 11px 16px 11px 11px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .st button:hover { background: var(--plocha-2); } .st button > span:nth-child(2) { flex: 1; }
  .logo { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 11px; color: #fff; font: 850 16px var(--pismo-titul); } b, small { display: block; } b { color: var(--text); font-weight: 680; } small { font-size: 13.5px; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; }
</style>
