<script lang="ts">
  import { app, chod, hladaj, modul, platneZoznamy, rad, rychlost, titulyTematickeho, type Volba } from '../lib/stav.svelte'
  import { def, type Stranka } from '../lib/moduly'
  import { tok } from '../lib/slovnik'
  import { KATEGORIE, POVODNE, albumy, interpreti, radia, skladby, stanice, tituly, vZdroji } from '../lib/udaje'
  import { otvorPonuku, ponuka } from '../lib/ponuka.svelte'
  import Ikona from './Ikona.svelte'
  import Kvet from './Kvet.svelte'
  const tematicke = $derived(platneZoznamy())
  const casti = $derived(def(modul()).menu)
  const bezi = $derived(rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje') : [])
  const vrade = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove').length)
  const celkom = $derived(bezi.length ? bezi.reduce((a, u) => a + u.p * u.gb, 0) / bezi.reduce((a, u) => a + u.gb, 0) : vrade ? 0 : 1)
  /* Kategórií býva veľa, preto sa dajú pripnúť hore. */
  const druh = $derived(app.stranka === 'tvfilmy' ? 'film' : app.stranka === 'tvserialy' ? 'serial' : null)
  const stanicove = $derived(app.stranka === 'ziva' || app.stranka === 'program')
  const pevna = (m: string) => m === 'Všetky' || m === 'Môj program'
  const kategorie = $derived.by((): [string, number][] => {
    if (druh) return [['Všetky', tituly.filter((t) => t.druh === druh && vZdroji(t, 'IPTV')).length], ...KATEGORIE[druh].map(([n, p]) => [n, tituly.filter((t) => t.druh === druh && vZdroji(t, 'IPTV') && p(t)).length] as [string, number])]
    const mena = [...new Set(stanice.map((s) => s.skupina))]
    mena.sort((a, b) => +app.pripnute.includes(b) - +app.pripnute.includes(a))
    return [['Môj program', app.mojProgram.length], ['Všetky', stanice.length], ...mena.map((m) => [m, stanice.filter((s) => s.skupina === m).length] as [string, number])]
  })
  const vybrana = $derived(druh ? app.kategoria[druh] : app.stranka === 'program' ? app.skupinaProgramu : app.skupina)
  const vidno = $derived(kategorie.filter(([m, n]) => (n || pevna(m))))
  /** Koľko čoho je – priamo pri položke ponuky. */
  const pocty = $derived<Partial<Record<Stranka, number>>>({
    ziva: stanice.length, tvfilmy: tituly.filter((t) => t.druh === 'film' && vZdroji(t, 'IPTV')).length, tvserialy: tituly.filter((t) => t.druh === 'serial' && vZdroji(t, 'IPTV')).length, tvpozriet: app.pozriet.length,
    ...(app.ucty.hudba ? { hudba: albumy.length, interpreti: interpreti.length, skladby: skladby.length } : {}), radia: radia.length + app.vlastneRadia.length,
    filmy: tituly.filter((t) => t.druh === 'film' && vZdroji(t, 'Kinovna')).length, serialy: tituly.filter((t) => t.druh === 'serial' && vZdroji(t, 'Kinovna')).length,
  })
  const hladaSa = $derived(modul() === 'tv' ? 'Hľadať v televízii' : modul() === 'kinovna' ? 'Hľadať v Kinovni' : modul() === 'lyra' ? 'Hľadať v LÝRE' : '')
  function vyber(m: string) { if (druh) app.kategoria[druh] = m; else if (app.stranka === 'program') app.skupinaProgramu = m; else app.skupina = m }
  function pripni(m: string) { app.pripnute = app.pripnute.includes(m) ? app.pripnute.filter((x) => x !== m) : [...app.pripnute, m] }
</script>

<nav class="bok" aria-label={`Ponuka ${def(modul()).text}`}>
  {#if hladaSa}<label class="hladat sirsie"><Ikona meno="hladat" v={17} /><input id="hladat-v-module" value={app.hladane} oninput={(e) => hladaj(e.currentTarget.value)} onkeydown={(e) => { if (e.key === 'Escape' && app.hladane) { e.stopPropagation(); hladaj('') } }} placeholder={hladaSa} aria-label={hladaSa} autocomplete="off" />{#if app.hladane}<button onclick={() => hladaj('')} aria-label="Zmazať hľadanie" title="Zmazať"><Ikona meno="x" v={15} /></button>{/if}</label>{/if}
  <div class="posun posuv">
    {#each casti as { nadpis, polozky } (polozky[0]!.id)}
      {#if nadpis}<h2>{nadpis}</h2>{/if}
      <ul>
        {#each polozky.filter((x) => app.ano[x.id as Volba] !== false) as { id, text, ikona } (id)}
          <li><button aria-current={app.stranka === id ? 'page' : undefined} onclick={() => chod(id)} title={text}><Ikona meno={ikona} v={21} /><span>{text}</span>{#if pocty[id]}<small class="cisla">{pocty[id]!.toLocaleString('sk')}</small>{/if}</button></li>
        {/each}
      </ul>
    {/each}
    {#if modul() === 'kinovna' && tematicke.length}
      <h2>Tematické zoznamy</h2>
      <ul>{#each tematicke as z (z.id)}<li class="tem" class:otv={ponuka.otvorena?.kluc === z.id}><button oncontextmenu={(e) => otvorPonuku(e, z)} aria-current={app.stranka === 'tematicky' && app.tematicky === z.id ? 'page' : undefined} onclick={() => chod('tematicky', { tematicky: z.id })} title={z.nazov}><Ikona meno={z.ikona ?? 'iskra'} v={21} /><span>{z.nazov}</span><small class="cisla">{titulyTematickeho(z).length}</small></button><button class="bodky" data-ponuka onclick={(e) => otvorPonuku(e, z)} aria-haspopup="menu" aria-label={`Možnosti zoznamu ${z.nazov}`} title="Možnosti"><Ikona meno="viac" v={18} /></button></li>{/each}</ul>
    {/if}
    {#if druh || stanicove}
      <div class="kat sirsie">
        <h2>Kategórie</h2>
        <ul>
          {#each vidno as [m, n] (m)}
            <li class:vyb={vybrana === m}>
              <button aria-pressed={vybrana === m} onclick={() => vyber(m)} title={POVODNE[m]}><span>{m}</span><small class="cisla">{n}</small></button>
              {#if m === 'Môj program'}<button class="pripni je" onclick={() => chod('mojprogram')} aria-label="Zostaviť Môj program" title="Zostaviť Môj program"><Ikona meno="nastavenia" v={16} /></button>{/if}
              {#if !druh && !pevna(m)}<button class="pripni" class:je={app.pripnute.includes(m)} onclick={() => pripni(m)} aria-label={`${app.pripnute.includes(m) ? 'Odopnúť' : 'Pripnúť hore'} ${m}`} title={app.pripnute.includes(m) ? 'Odopnúť' : 'Pripnúť hore'}><Ikona meno="spendlik" v={16} /></button>{/if}
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  </div>
  <button class="prave" onclick={() => chod('stahovanie')}>
    <Kvet p={celkom} stoji={!bezi.length && vrade > 0} />
    <span>{#if bezi.length}<b class="cisla">{tok(rychlost())}</b><small>Sťahujú sa {bezi.length} súbory</small>{:else if vrade}<b>Pozastavené</b><small>{vrade} v poradí</small>{:else}<b>Všetko stiahnuté</b><small>Nič nečaká</small>{/if}</span>
  </button>
</nav>

<style>
  nav { grid-area: bok; display: flex; flex-direction: column; gap: 10px; padding: 10px 0 14px; background: var(--panel); min-height: 0; }
  .posun { flex: 1; min-height: 0; padding: 0 12px; scrollbar-color: transparent transparent; } .posun:hover { scrollbar-color: var(--ciara-2) transparent; }
  h2 { margin: 18px 12px 6px; font: 600 13px var(--pismo); letter-spacing: 0; color: var(--text-3); }
  li + li { margin-top: 2px; }
  li button { display: flex; align-items: center; gap: 13px; width: 100%; height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; color: var(--text-2); transition: background-color 0.15s, color 0.15s; }
  li button:hover { background: var(--plocha); color: var(--text); }
  li button[aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  li span { flex: 1; }
  .tem { position: relative; } .tem .bodky { position: absolute; right: 4px; top: 4px; width: 32px; height: 32px; padding: 0; justify-content: center; border-radius: 9px; opacity: 0; background: var(--plocha); color: var(--text-2); } .tem .bodky:hover { background: var(--plocha-2); } .tem:hover .bodky, .tem .bodky:focus-visible, .otv .bodky { opacity: 1; }
  .kat li { position: relative; display: flex; border-radius: 10px; } .kat li:hover { background: var(--plocha); } .kat li.vyb { background: var(--plocha-2); }
  .kat li button { height: auto; min-height: 34px; padding: 6px 12px; border-radius: 10px; line-height: 1.28; font-size: 14.5px; background: none; } .kat .vyb button { color: var(--text); }
  li small { font-size: 13px; font-weight: 550; color: var(--text-3); } [aria-current] small { color: inherit; }
  .kat small { font-size: 13px; font-weight: 550; color: var(--text-3); }
  .kat .pripni { flex: none; width: 32px; padding: 0; justify-content: center; opacity: 0; } .kat li:hover .pripni, .kat .pripni.je, .kat .pripni:focus-visible { opacity: 1; } .kat .pripni.je { color: var(--akcent-text); }
  .hladat { display: flex; align-items: center; gap: 8px; height: 40px; flex: none; margin: 0 12px; padding: 0 11px; border-radius: 10px; background: var(--plocha); color: var(--text-3); box-shadow: inset 0 0 0 1px var(--ciara); } .hladat input { flex: 1; width: 100%; border: 0; background: none; color: var(--text); font-size: 14px; } .hladat input::placeholder { color: var(--text-3); } .hladat input:focus-visible { outline: none; } .hladat:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); }
  .prave { display: flex; align-items: center; gap: 12px; margin: 0 12px; padding: 10px 12px; border-radius: 14px; background: var(--plocha); }
  .prave:hover { background: var(--plocha-2); }
  .prave b { display: block; font: 750 17px/1.2 var(--pismo-titul); }
  .prave small { font-size: 13px; color: var(--text-3); }
  @media (max-width: 640px) {
    nav, .posun { padding: 0; } .posun { display: flex; gap: 6px; padding: 8px 14px; overflow-x: auto; scrollbar-width: none; }
    ul { display: contents; } li + li { margin: 0; } li { flex: none; }
    li button { height: 36px; padding: 0 14px; gap: 8px; border-radius: 18px; background: var(--plocha); font-size: 14px; }
    h2, .prave, .sirsie { display: none; }
  }
</style>
