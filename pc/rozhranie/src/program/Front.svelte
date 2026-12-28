<script lang="ts">
  /* Front „Na stiahnutie“: nič sa nesťahuje, kým to človek nepovie. Rovnaký vedľa TV programu aj na stránke Sťahovanie. */
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Kvet from '../komponenty/Kvet.svelte'
  import { trvanie } from '../lib/slovnik'
  import { app, riadok, urob, vKinovni } from './stav.svelte'
  import type { Polozka, Stopa } from './most'
  let { siroky = false }: { siroky?: boolean } = $props()
  const polozky = $derived(app.stahovanie?.navrh ?? [])
  const cakajuce = $derived(app.stahovanie?.cakajuce ?? [])
  const nedostupne = $derived(app.stahovanie?.nedostupne ?? [])
  const bezi = $derived((app.stahovanie?.ulohy ?? []).filter((u) => u.stav === 'bezi' || u.stav === 'caka'))
  const hotovo = $derived(!bezi.length && !!app.stahovanie?.ulohy.some((u) => u.stav === 'hotova'))
  const spolu = $derived(polozky.reduce((a, p) => a + (p.polozka.dlzka_s ?? 0), 0))
  const minuty = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
  const skupiny = (p: Polozka): [string, Stopa[]][] => ([['Zvuk', 'zvuk'], ['Titulky', 'titulky']] as const).map(([n, d]) => [n, p.stopy.filter((s) => s.druh === d)])
  const obraz = (p: Polozka) => p.stopy.find((s) => s.druh === 'obraz')
</script>

<section class:siroky aria-label="Na stiahnutie">
  <div class="nadpis"><h2>Na stiahnutie{#if polozky.length}&nbsp;<span class="tlmene cisla">{polozky.length}</span>{/if}</h2>{#if spolu}<span class="tlmene cisla">spolu {minuty(spolu)}</span>{/if}
    {#if siroky && polozky.length > 1}<span class="volno"></span><button class="tl hlavne" onclick={() => urob('navrh', { urob: 'vsetko' })}><Ikona meno="stiahnut" v={18} />Stiahnuť všetko</button>{/if}</div>
  <ul class="posuv">
    {#each polozky as p (p.kluc)}
      <li>
        <div class="hlavicka"><div><h3>{p.polozka.nazov}</h3><p class="cisla">{riadok(p.polozka)}</p>{#if p.kinovna}<p class="mam"><Ikona meno="film" v={15} />{vKinovni(p.kinovna)}</p>{/if}</div>
          <button class="tl tiche ikona" onclick={() => urob('navrh', { urob: 'odobrat', kluc: p.kluc })} title="Odobrať" aria-label={`Odobrať ${p.polozka.nazov}`}><Ikona meno="x" v={18} /></button></div>
        {#if p.stav === 'hotovo'}
          {#each skupiny(p) as [n, v] (n)}
            <div class="stopy"><span>{n}</span><div>
              {#each v as s (s.id)}<button aria-pressed={s.oznacena} disabled={!s.zapisatelna} title={s.dovod ?? (s.vynechat === 'opis' ? 'Zvukový opis sa sám neoznačuje, zmeníš to v Nastaveniach' : s.podrobnosti)} onclick={() => urob('navrh', { urob: 'stopa', kluc: p.kluc, id: s.id, ano: !s.oznacena })}><Ikona meno={s.oznacena ? 'fajka' : 'x'} v={15} />{s.meno || s.podrobnosti}</button>
                {#if !s.oznacena && s.vynechat === 'da'}<button class="vzdy" onclick={() => urob('navrh', { urob: 'vynechat', kluc: p.kluc, id: s.id, ano: true })}>Vynechávať vždy</button>
                {:else if !s.oznacena && s.vynechat === 'vzdy'}<small>vynecháva sa vždy</small><button class="vzdy" onclick={() => urob('navrh', { urob: 'vynechat', kluc: p.kluc, id: s.id, ano: false })}>Zrušiť</button>{/if}{:else}<i>žiadne</i>{/each}</div>
            </div>
          {/each}
          {#if obraz(p)}<p class="obraz">Obraz {obraz(p)!.podrobnosti.split(' · ').slice(0, 2).join(' · ')}</p>{/if}
        {:else if p.stav === 'zistuje'}<p class="sprava bezi">Zisťujem zvuk a titulky …</p>
        {:else if p.stav === 'odlozene'}<p class="sprava">Zvuk a titulky zistím, keď skončí sťahovanie. Bez výberu sa stiahne všetko.</p>
        {:else}<p class="sprava">Zvuk a titulky sa nepodarilo zistiť. Stiahne sa všetko. <button class="odkaz" onclick={() => urob('navrh', { urob: 'znova', kluc: p.kluc })}>Skúsiť znova</button></p>{/if}
        <button class="tl" onclick={() => urob('navrh', { urob: 'stiahnut', kluc: p.kluc })}><Ikona meno="stiahnut" v={17} />Stiahnuť</button>
      </li>
    {:else}
      {#if !nedostupne.length && !cakajuce.length}<li class="nic"><Kresba meno={hotovo ? 'vsetko-stiahnute' : 'front-prazdny'} v={siroky ? 190 : 150} />{#if hotovo}<p><b>Všetko je stiahnuté.</b></p>{/if}<p>{siroky ? app.stav?.vod ? 'Relácie vyberieš v TV programe, filmy a seriály na ich kartách.' : 'Relácie vyberieš v TV programe.' : 'Klikni na reláciu, ktorá sa už vysielala. Pridá sa sem.'}</p><p class="male">Sťahovať sa začne, až keď dáš Stiahnuť.</p></li>{/if}
    {/each}
    {#each cakajuce as c (c.kluc)}
      <li class="caka">
        <div class="hlavicka"><div><h3>{c.nazov}</h3><p class="cisla">{riadok(c)}</p></div>
          <button class="tl tiche ikona" onclick={() => urob('navrh', { urob: 'odobrat', kluc: c.kluc })} title="Odobrať" aria-label={`Odobrať ${c.nazov}`}><Ikona meno="x" v={18} /></button></div>
        <p class="sprava">Ešte sa nevysielala. Stiahnuť sa bude dať po skončení.</p>
      </li>
    {/each}
    {#each nedostupne as n (n.kluc)}
      <li class="nejde">
        <div class="hlavicka"><div><h3>{n.nazov}</h3><p class="cisla">{riadok({ nazov: n.nazov, stanica: n.stanica, od: n.od, dlzka_s: null })}</p></div>
          <button class="tl tiche ikona" onclick={() => urob('navrh', { urob: 'skryt', kluc: n.kluc })} title="Skryť" aria-label={`Skryť ${n.nazov}`}><Ikona meno="x" v={18} /></button></div>
        <p class="sprava">Z Večernice sa nedá stiahnuť. {n.dovod}</p>
      </li>
    {/each}
  </ul>
  {#if !siroky && bezi.length}<div class="pata teraz"><button onclick={() => (app.stranka = 'stahovanie')} title="Otvoriť Sťahovanie"><Kvet p={bezi[0]!.podiel ?? 0} v={40} stoji={bezi[0]!.stav !== 'bezi'} /><span><b class="jeden">{bezi[0]!.polozka.nazov}</b><small class="cisla">{bezi[0]!.podiel === null ? 'Pripájam sa …' : `Sťahuje sa, ${Math.floor(bezi[0]!.podiel * 100)} %`}{bezi.length > 1 ? ` · ďalšie v poradí: ${bezi.length - 1}` : ''}</small></span></button></div>{/if}
  {#if !siroky && polozky.length > 1}<div class="pata"><button class="tl hlavne velke" onclick={() => urob('navrh', { urob: 'vsetko' })}><Ikona meno="stiahnut" v={19} />Stiahnuť všetko</button></div>{/if}
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; }
  .nadpis { display: flex; align-items: baseline; gap: 12px; padding: 16px 18px 12px; } .volno { flex: 1; }
  .siroky .nadpis { padding: 0 0 12px; align-items: center; }
  ul { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; padding: 2px 12px 14px; }
  .siroky ul { overflow: visible; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(400px, 1fr)); }
  li { display: flex; flex-direction: column; gap: 9px; padding: 14px; border-radius: 14px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); }
  .hlavicka { display: flex; align-items: flex-start; gap: 8px; } .hlavicka div { flex: 1; } h3 { font-size: 16px; } .hlavicka p { margin-top: 2px; font-size: 14px; color: var(--text-2); }
  .hlavicka .mam { display: flex; align-items: center; gap: 6px; font-weight: 700; color: var(--dobre); }
  .hlavicka .tl { margin: -6px -8px 0 0; }
  .stopy { display: grid; grid-template-columns: 52px minmax(0, 1fr); gap: 6px; } .stopy div { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; } .stopy > span { padding-top: 5px; font-size: 13.5px; font-weight: 650; color: var(--text-2); } .stopy i { font-style: normal; font-size: 14px; color: var(--text-3); }
  .stopy button { display: inline-flex; align-items: center; gap: 5px; min-height: 30px; padding: 3px 11px 3px 8px; border-radius: 15px; font-size: 13.5px; font-weight: 600; color: var(--text-3); text-decoration: line-through; box-shadow: inset 0 0 0 1.5px var(--ciara-2); }
  .stopy [aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); text-decoration: none; box-shadow: none; } .stopy button:disabled { opacity: 0.6; cursor: default; }
  .stopy .vzdy { min-height: 26px; padding: 2px 4px; color: var(--akcent-text); text-decoration: underline; box-shadow: none; } .stopy small { font-size: 13.5px; color: var(--text-2); }
  .obraz, .sprava { font-size: 13.5px; color: var(--text-2); } .bezi { animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } }
  .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
  li > .tl { align-self: flex-start; }
  .nejde, .caka { background: none; } .nejde .sprava { color: var(--zle); }
  .nic { align-items: center; padding: 34px 20px; text-align: center; background: none; box-shadow: inset 0 0 0 1.5px var(--ciara); color: var(--text-2); }
  .pata { padding: 12px; box-shadow: inset 0 1px 0 var(--ciara); } .pata .tl { width: 100%; } .teraz button { display: flex; align-items: center; gap: 12px; width: 100%; padding: 4px 6px; border-radius: 10px; } .teraz button:hover { background: var(--plocha-2); } .teraz b, .teraz small { display: block; } .teraz small { font-size: 13.5px; color: var(--text-2); }
</style>
