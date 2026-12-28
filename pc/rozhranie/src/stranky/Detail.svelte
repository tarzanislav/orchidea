<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import { S } from '../lib/slovnik'
  import { app, hraj, hrajTitul, oznam, prepniChcem, spat, stiahni, stiahniTitul } from '../lib/stav.svelte'
  import { TERAZ, cas, diely, stanice, tituly, type Titul } from '../lib/udaje'
  let { t }: { t: Titul } = $props()
  let seria = $state(2)
  let zdroj = $state(0)
  const zdroje = $derived([{ zdroj: t.zdroj, kvalita: t.kvalita, zvuk: t.zvuk[0]! }, ...(t.aj ? [t.aj] : [])])
  const vTv = $derived(stanice.flatMap((s) => s.program.filter((r) => r.nazov === t.nazov && r.do > TERAZ).map((r) => ({ s, r })))[0])
  const chcem = $derived(app.chcem.includes(t.id))
  const blizke = (x: Titul) => x.zaner.filter((z) => t.zaner.includes(z)).length + (x.druh === t.druh ? 0.5 : 0)
  const podobne = $derived(tituly.filter((x) => x.id !== t.id).sort((a, b) => blizke(b) - blizke(a)).slice(0, 7))
  const velke = (s: string) => s[0]!.toUpperCase() + s.slice(1)
</script>

<article>
  <div class="pozadie" style:view-transition-name={app.prelet ? null : 'plagat'}><Obraz scena={t.scena} paleta={t.paleta} /></div>
  <button class="tl spat" onclick={spat}><Ikona meno="vlavo" v={18} />{S.spat}</button>
  <div class="hlavna">
    <h1>{t.nazov}</h1>
    <p class="udaje"><span class="hv"><Ikona meno="plna" v={17} />{t.hodnotenie.toLocaleString('sk')}</span><span>{t.rok}</span><span>{t.dlzka}</span><span>{t.zaner.join(', ')}</span><span>{t.kvalita}</span></p>
    <p class="popis">{t.popis}</p>
    <div class="tl-rad">
      <button class="tl hlavne velke" onclick={() => hrajTitul(t)}><Ikona meno="hrat" />{t.priebeh ? (t.diel ? `Pokračovať, ${t.diel}` : `Pokračovať, zostáva ${t.zostava}`) : S.prehrat}</button>
      <button class="tl velke" onclick={() => stiahniTitul(t)}><Ikona meno="stiahnut" />{S.stiahnut}</button>
      <button class="tl ikona velke" aria-pressed={chcem} onclick={() => prepniChcem(t.id)} aria-label="Chcem vidieť" title={chcem ? 'Odobrať z Chcem vidieť' : 'Pridať do Chcem vidieť'}><Ikona meno={chcem ? 'zalozkaplna' : 'zalozka'} /></button>
    </div>
    <dl><div><dt>Zvuk</dt><dd>{t.zvuk.map(velke).join(', ')}</dd></div><div><dt>Titulky</dt><dd>{t.titulky.map(velke).join(', ')}</dd></div>{#if zdroje.length < 2 && !vTv}<div><dt>Zdroj</dt><dd>{t.zdroj}</dd></div>{/if}</dl>
    {#if zdroje.length > 1 || vTv}<div class="odkial" role="group" aria-label="Odkiaľ prehrať">
      {#each zdroje as z, i (z.zdroj)}<button aria-pressed={zdroj === i} onclick={() => (zdroj = i)}><Ikona meno={zdroj === i ? 'fajka' : z.zdroj === 'IPTV' ? 'ziva' : 'film'} v={18} /><span><b>{z.zdroj}</b><small>{z.kvalita}, {z.zvuk}</small></span></button>{/each}
      {#if vTv}<button onclick={() => vTv.r.od <= TERAZ ? hraj({ druh: 'tv', nazov: vTv.s.nazov, pod: '', stanica: vTv.s }, true) : oznam(`Pripomeniem ti ${t.nazov} päť minút vopred`)}><Ikona meno={vTv.r.od <= TERAZ ? 'ziva' : 'zvonec'} v={18} /><span><b>{vTv.s.nazov}</b><small>{vTv.r.od <= TERAZ ? `práve beží, do ${cas(vTv.r.do)}` : `dnes o ${cas(vTv.r.od)}`}</small></span></button>{/if}
    </div>{/if}
  </div>
</article>

<div class="stranka">
  {#if t.druh === 'serial'}
    <section>
      <div class="hlava"><h2>Diely</h2>{#if t.sezony! > 1}<div class="pilulky">{#each Array.from({ length: t.sezony! }, (_, i) => i + 1) as n (n)}<button class="pilulka" aria-pressed={seria === n} onclick={() => (seria = n)}>{n}. séria</button>{/each}</div>{/if}<span class="volno"></span><button class="tl" onclick={() => stiahni({ nazov: `${t.nazov}, ${seria}. séria`, pod: `${diely.length} dielov · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: 18.9 })}><Ikona meno="stiahnut" v={18} />Stiahnuť sériu</button></div>
      <ol>
        {#each diely as [nazov, dlzka, p], i (nazov)}
          {@const videl = seria < 2 ? 1 : seria > 2 ? 0 : p}
          <li><button onclick={() => hraj({ druh: 'video', nazov: t.nazov, pod: `${seria}. séria, ${i + 1}. diel: ${nazov}`, titul: { ...t, priebeh: videl === 1 ? 0 : videl } })}>
            <span class="ukazka"><Obraz scena={t.scena} paleta={t.paleta} semienko={i + 5} /><span class="hr"><Ikona meno="hrat" v={20} /></span>{#if videl > 0 && videl < 1}<span class="priebeh"><i style:width={`${videl * 100}%`}></i></span>{/if}</span>
            <span><b class="jeden">{i + 1}. {nazov}</b><small>{dlzka}{videl === 1 ? ', pozreté' : videl ? ', rozpozerané' : ''}</small></span>
          </button></li>
        {/each}
      </ol>
    </section>
  {/if}
  {#if podobne.length}<section><h2>Podobné</h2><div class="rad">{#each podobne as x (x.id)}<Plagat t={x} sirka={150} />{/each}</div></section>{/if}
</div>

<style>
  article { position: relative; min-height: min(620px, 74vh); display: flex; align-items: flex-end; overflow: hidden; border-top-left-radius: 14px; }
  .pozadie { position: absolute; inset: 0; transform: scale(1.34); transform-origin: 0 58%; mask-image: linear-gradient(#000 45%, transparent); }
  article::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, color-mix(in oklab, var(--pozadie) 94%, transparent) 8%, color-mix(in oklab, var(--pozadie) 66%, transparent) 44%, transparent 70%), linear-gradient(transparent 56%, var(--pozadie)); }
  .spat { position: absolute; top: 20px; left: 32px; z-index: 2; background: var(--panel); }
  .hlavna { position: relative; z-index: 1; width: min(680px, 100%); padding: 90px 32px 18px; }
  h1 { font-size: clamp(34px, 4.6vw, 62px); font-weight: 880; letter-spacing: -0.03em; line-height: 1; }
  .udaje { display: flex; flex-wrap: wrap; gap: 4px 18px; margin: 16px 0 14px; font-weight: 600; } .hv { display: inline-flex; align-items: center; gap: 6px; color: var(--zlata); }
  .popis { max-width: 58ch; font-size: 16px; line-height: 1.55; }
  .tl-rad { display: flex; gap: 10px; margin: 22px 0 20px; flex-wrap: wrap; }
  dl { display: grid; gap: 5px; font-size: 14px; } dl div { display: grid; grid-template-columns: 74px minmax(0, 1fr); } dt { color: var(--text-2); } dd { font-weight: 550; }
  .odkial { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; } .odkial button { display: flex; align-items: center; gap: 11px; padding: 9px 16px 9px 13px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); } .odkial button:hover { background: var(--plocha-2); } .odkial [aria-pressed='true'] { box-shadow: inset 0 0 0 2px var(--akcent-nad); } .odkial [aria-pressed='true'] :global(svg) { color: var(--akcent-text); } .odkial small { color: var(--text-2); }
  section + section { margin-top: 34px; } section > h2 { margin-bottom: 12px; } .hlava { margin-bottom: 14px; }
  ol { margin: 0; padding: 0; list-style: none; display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 20px 16px; }
  ol button { width: 100%; } .ukazka { position: relative; display: block; aspect-ratio: 16 / 9; border-radius: var(--r-stred); overflow: hidden; margin-bottom: 9px; }
  b, small { display: block; } b { font-weight: 650; } small { font-size: 13px; color: var(--text-3); }
  .hr { position: absolute; inset: 0; margin: auto; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } button:hover .hr, button:focus-visible .hr { opacity: 1; }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.3); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  @media (max-width: 760px) { .hlavna { padding-inline: 16px; } .spat { left: 16px; } article::after { background: linear-gradient(transparent, var(--pozadie) 82%); } }
</style>
