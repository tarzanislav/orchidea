<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, velkost } from '../lib/slovnik'
  import { app, hrajDiel, hrajStanicu, hrajTitul, modul, oznam, prepniChcem, prepniOblubene, prepniPozrete, spat, stiahni, stiahniTitul } from '../lib/stav.svelte'
  import { TERAZ, cas, diely, podrobnosti, stanice, tituly, type Titul } from '../lib/udaje'
  let { t }: { t: Titul } = $props()
  // svelte-ignore state_referenced_locally – detail sa pri inom titule vytvorí nanovo
  let seria = $state(t.sezony && t.sezony > 1 ? 2 : 1)
  let zdroj = $state(0)
  let verzia = $state('auto')
  let zvuk = $state('auto')
  let tit = $state('auto')
  let doZoznamu = $state(false)
  let videne = $state<string[]>([])
  const p = $derived(podrobnosti(t))
  const vTv = $derived(stanice.flatMap((s) => s.program.filter((r) => r.nazov === t.nazov && r.do > TERAZ).map((r) => ({ s, r })))[0])
  const blizke = (x: Titul) => x.zaner.filter((z) => t.zaner.includes(z)).length + (x.druh === t.druh ? 0.5 : 0)
  const podobne = $derived(tituly.filter((x) => x.id !== t.id).sort((a, b) => blizke(b) - blizke(a)).slice(0, 9))
  const velke = (s: string) => s[0]!.toUpperCase() + s.slice(1)
  const jazyk = (s: string) => velke(s).replace(/^Český/, 'Čeština').replace(/^Slovenský/, 'Slovenčina').replace(/^Pôvodný/, `Pôvodný (${p.jazyk})`)
  const male = (s: string) => s[0]!.toLowerCase() + s.slice(1)
  const jazykT = (s: string) => ({ slovenské: 'Slovenské', české: 'České' })[s] ?? velke(s)
  /* Automatika ako na krabičke: zvuk čeština, slovenčina, angličtina, pôvodný; titulky len k cudziemu zvuku. */
  const autoZvuk = $derived(['český', 'slovenský', 'pôvodný'].flatMap((j) => t.zvuk.filter((z) => z.startsWith(j)))[0]!)
  const zdroje = $derived([{ zdroj: t.zdroj, kvalita: t.kvalita, zvuk: autoZvuk }, ...(t.aj ? [t.aj] : [])])
  const autoTit = $derived(autoZvuk.startsWith('pôvodný') ? 'české' : 'vypnuté')
  const popisDielu = ['Vlak odchádza o hodinu skôr a nikto nevie prečo.', 'V kupé ostal len kabát a lístok bez dátumu.', 'Ema nájde v archíve dve mapy tej istej trate.', 'Pasažier, ktorého nikto nevidel nastúpiť, chce vystúpiť.', 'Uprostred tunela zhasnú svetlá aj rádio.', 'List bez adresy sa vráti po dvadsiatich rokoch.', 'Zastávka na znamenie, ktorú nikto nedal.', 'Na konečnej čaká niekto, kto tam nemal byť.']
  const videl = (i: number) => (videne.includes(`${seria}-${i}`) ? 1 : t.priebeh || t.sezony! > 1 ? (seria < 2 ? 1 : seria > 2 ? 0 : (diely[i]![2] as number)) : 0)
  function prepniDiel(i: number) { const k = `${seria}-${i}`; videne = videne.includes(k) ? videne.filter((x) => x !== k) : [...videne, k] }
</script>

<article>
  <div class="pozadie" style:view-transition-name={app.prelet ? null : 'plagat'}><Obraz scena={t.scena} paleta={t.paleta} /></div>
  <button class="tl spat" onclick={spat}><Ikona meno="vlavo" v={18} />{S.spat}</button>
  <div class="hlavna">
    <h1>{t.nazov}</h1>
    {#if p.original !== t.nazov}<p class="orig">{p.original}</p>{/if}
    <p class="udaje"><span class="hv"><Ikona meno="plna" v={17} />{t.hodnotenie.toLocaleString('sk')}</span><span>{t.rok}</span><span>{t.dlzka}</span><span>{t.zaner.join(', ')}</span><span>{p.krajina}</span><span>{p.vek}</span></p>
    <p class="popis">{t.popis}</p>
    <div class="tl-rad">
      <button class="tl hlavne velke" onclick={() => hrajTitul(t)}><Ikona meno="hrat" />{t.priebeh ? (t.diel ? `Pokračovať, ${t.diel}` : `Pokračovať, zostáva ${t.zostava}`) : S.prehrat}</button>
      {#if t.priebeh}<button class="tl velke" onclick={() => hrajTitul(t, true)}>{S.odZaciatku}</button>{/if}
      <button class="tl velke" onclick={() => stiahniTitul(t)}><Ikona meno="stiahnut" />{S.stiahnut}</button>
      <button class="tl ikona velke" aria-pressed={app.pozrete.includes(t.id)} onclick={() => prepniPozrete(t.id)} aria-label="Pozreté" title={app.pozrete.includes(t.id) ? 'Označiť ako nepozreté' : 'Označiť ako pozreté'}><Ikona meno={app.pozrete.includes(t.id) ? 'fajka' : 'oko'} /></button>
      <button class="tl ikona velke" aria-pressed={app.oblubeneTituly.includes(t.id)} onclick={() => prepniOblubene(t.id)} aria-label="Obľúbené" title={app.oblubeneTituly.includes(t.id) ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={app.oblubeneTituly.includes(t.id) ? 'plna' : 'hviezda'} /></button>
      <button class="tl ikona velke" aria-pressed={app.chcem.includes(t.id)} onclick={() => prepniChcem(t.id)} aria-label="Chcem vidieť" title={app.chcem.includes(t.id) ? 'Odobrať z Chcem vidieť' : 'Pridať do Chcem vidieť'}><Ikona meno={app.chcem.includes(t.id) ? 'zalozkaplna' : 'zalozka'} /></button>
      {#if modul() === 'kinovna' || t.aj || t.zdroj === 'Kinovna'}<span class="zoz"><button class="tl ikona velke" aria-expanded={doZoznamu} onclick={() => (doZoznamu = !doZoznamu)} aria-label="Pridať do zoznamu" title="Pridať do zoznamu"><Ikona meno="doZoznamu" /></button>
        {#if doZoznamu}<span class="mz" role="group" aria-label="Pridať do zoznamu">{#each app.zoznamy as z (z.nazov)}{@const je = z.tituly.includes(t.id)}<button aria-pressed={je} onclick={() => (z.tituly = je ? z.tituly.filter((x) => x !== t.id) : [...z.tituly, t.id])}><i><Ikona meno="fajka" v={15} /></i>{z.nazov}</button>{/each}</span>{/if}</span>{/if}
    </div>
    <div class="volby">
      <Vyber nazov="Verzia" moznosti={[{ id: 'auto', text: `Automaticky, ${p.verzie[0]!.nazov}`, pod: 'Podľa rýchlosti linky' }, ...p.verzie.map((v) => ({ id: v.nazov, text: v.nazov, pod: `${v.kvalita}, ${velkost(v.gb)}` }))]} vybrane={[verzia]} zmen={(v) => (verzia = v[0]!)} />
      <Vyber nazov="Zvuk" moznosti={[{ id: 'auto', text: `Automaticky, ${male(jazyk(autoZvuk))}`, pod: 'Poradie jazykov je v Nastaveniach' }, ...t.zvuk.map((z) => ({ id: z, text: jazyk(z) }))]} vybrane={[zvuk]} zmen={(v) => (zvuk = v[0]!)} />
      <Vyber nazov="Titulky" moznosti={[{ id: 'auto', text: `Automaticky, ${autoTit}`, pod: 'Len k cudziemu zvuku' }, { id: 'vypnuté', text: 'Vypnuté' }, ...t.titulky.map((z) => ({ id: z, text: jazykT(z) }))]} vybrane={[tit]} zmen={(v) => (tit = v[0]!)} />
    </div>
    {#if zdroje.length > 1 || vTv}<div class="odkial" role="group" aria-label="Odkiaľ prehrať">
      {#each zdroje as z, i (z.zdroj)}<button aria-pressed={zdroj === i} onclick={() => (zdroj = i)}><Ikona meno={zdroj === i ? 'fajka' : z.zdroj === 'IPTV' ? 'ziva' : 'film'} v={18} /><span><b>{z.zdroj}</b><small>{z.kvalita}, {male(jazyk(z.zvuk))}</small></span></button>{/each}
      {#if vTv}<button onclick={() => vTv.r.od <= TERAZ ? hrajStanicu(vTv.s) : oznam(`Pripomeniem ti ${t.nazov} päť minút vopred`)}><Ikona meno={vTv.r.od <= TERAZ ? 'ziva' : 'zvonec'} v={18} /><span><b>{vTv.s.nazov}</b><small>{vTv.r.od <= TERAZ ? `práve beží, do ${cas(vTv.r.do)}` : `dnes o ${cas(vTv.r.od)}`}</small></span></button>{/if}
    </div>{/if}
  </div>
</article>

<div class="stranka">
  {#if t.druh === 'serial'}
    <section>
      <div class="hlava"><h2>Diely</h2><div class="pilulky">{#each Array.from({ length: t.sezony! }, (_, i) => i + 1) as n (n)}<button class="pilulka" aria-pressed={seria === n} onclick={() => (seria = n)}>{n}. séria</button>{/each}</div><span class="volno"></span>
        <button class="tl tiche" onclick={() => { videne = [...new Set([...videne, ...diely.map((_, i) => `${seria}-${i}`)])]; oznam(`${seria}. séria je označená ako pozretá`) }}><Ikona meno="fajka" v={18} />Celá séria pozretá</button>
        <button class="tl" onclick={() => stiahni({ nazov: `${t.nazov}, ${seria}. séria`, pod: `${diely.length} dielov · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: 18.9 })}><Ikona meno="stiahnut" v={18} />Stiahnuť sériu</button></div>
      <ol>
        {#each diely as [nazov, dlzka], i (nazov)}
          {@const v = videl(i)}
          <li>
            <button class="diel" onclick={() => hrajDiel(t, seria, i, v === 1 ? 0 : v)}>
              <span class="ukazka"><Obraz scena={t.scena} paleta={t.paleta} semienko={i + 5} /><span class="hr"><Ikona meno="hrat" v={20} /></span>{#if v > 0 && v < 1}<span class="priebeh"><i style:width={`${v * 100}%`}></i></span>{/if}</span>
              <span class="text"><b>{i + 1}. {nazov}</b><small class="cisla">{dlzka}{v > 0 && v < 1 ? ', rozpozerané' : ''}</small><span class="deje">{popisDielu[i]}</span></span>
            </button>
            <span class="akcie"><button class="tl tiche ikona" onclick={() => stiahni({ nazov: `${t.nazov}, ${seria}. séria, ${i + 1}. diel`, pod: `${nazov} · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: 2.4 })} aria-label={`Stiahnuť diel ${i + 1}`} title="Stiahnuť diel"><Ikona meno="stiahnut" v={19} /></button><button class="tl tiche ikona videl" class:je={v === 1} aria-pressed={v === 1} onclick={() => prepniDiel(i)} aria-label={`Diel ${i + 1} pozretý`} title={v === 1 ? 'Pozreté' : 'Označiť ako pozreté'}><Ikona meno="fajka" v={19} /></button></span>
          </li>
        {/each}
      </ol>
    </section>
  {/if}
  <section>
    <h2>Herci a tvorcovia</h2>
    <div class="rad">{#each p.herci as [m, postava] (postava)}<div class="osoba"><span style:background={`oklch(52% 0.09 ${(m.length * 47 + m.codePointAt(0)! * 13) % 360})`}>{m.split(' ').map((x) => x[0]).join('')}</span><b>{m}</b><small>{postava}</small></div>{/each}</div>
    <dl>{#each [['Réžia', p.rezia], ['Scenár', p.scenar], ['Hudba', p.hudba], ['Kamera', p.kamera]] as [a, b] (a)}<div><dt>{a}</dt><dd>{b}</dd></div>{/each}</dl>
  </section>
  {#if t.druh === 'film'}
    <section>
      <h2>Verzie</h2>
      <ul class="verzie">{#each p.verzie as v (v.nazov)}
        <li><span><b>{v.nazov}</b><small>{v.kvalita} · {velkost(v.gb)} · {v.subor}</small></span><span><small>Zvuk</small>{v.zvuk.map(jazyk).join(', ')}</span><span><small>Titulky</small>{v.titulky.map(jazykT).join(', ')}</span>
          <span class="akcie2"><button class="tl" onclick={() => hrajTitul(t)}><Ikona meno="hrat" v={18} />{S.prehrat}</button><button class="tl ikona" onclick={() => stiahniTitul(t)} aria-label={`Stiahnuť verziu ${v.nazov}`} title={S.stiahnut}><Ikona meno="stiahnut" v={18} /></button></span></li>{/each}</ul>
    </section>
  {/if}
  <section><h2>Podobné</h2><div class="rad">{#each podobne as x (x.id)}<Plagat t={x} sirka={150} />{/each}</div></section>
</div>

<style>
  article { position: relative; min-height: min(640px, 78vh); display: flex; align-items: flex-end; border-top-left-radius: 14px; }
  .pozadie { position: absolute; inset: 0; overflow: hidden; border-top-left-radius: 14px; mask-image: linear-gradient(#000 45%, transparent); } .pozadie > :global(.obraz) { transform: scale(1.34); transform-origin: 0 58%; }
  article::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, color-mix(in oklab, var(--pozadie) 95%, transparent) 10%, color-mix(in oklab, var(--pozadie) 82%, transparent) 46%, transparent 76%), linear-gradient(transparent 56%, var(--pozadie)); }
  .spat { position: absolute; top: 20px; left: 32px; z-index: 2; background: var(--panel); }
  .hlavna { position: relative; z-index: 1; width: min(900px, 100%); padding: 84px 32px 18px; }
  h1 { font-size: clamp(32px, 4vw, 54px); font-weight: 880; letter-spacing: -0.03em; line-height: 1.02; }
  .orig { margin-top: 6px; color: var(--text-2); font-weight: 550; }
  .udaje { display: flex; flex-wrap: wrap; gap: 4px 18px; margin: 14px 0 12px; font-weight: 600; } .hv { display: inline-flex; align-items: center; gap: 6px; } .hv :global(svg) { color: var(--zlata); }
  .popis { max-width: 58ch; font-size: 16px; line-height: 1.55; }
  .tl-rad { display: flex; gap: 10px; margin: 20px 0 14px; flex-wrap: wrap; } .volby { display: flex; gap: 8px; flex-wrap: wrap; }
  .zoz { position: relative; } .mz { position: absolute; top: calc(100% + 6px); left: 0; z-index: 20; display: grid; min-width: 220px; padding: 6px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); } .mz button { display: flex; align-items: center; gap: 10px; min-height: 38px; padding: 0 14px 0 10px; border-radius: 9px; font-weight: 600; white-space: nowrap; } .mz button:hover { background: var(--plocha-2); } .mz i { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 6px; color: transparent; box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .mz [aria-pressed='true'] i { background: var(--akcent); color: var(--na-akcente); box-shadow: none; }
  .odkial { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; } .odkial button { display: flex; align-items: center; gap: 11px; padding: 9px 16px 9px 13px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); } .odkial button:hover { background: var(--plocha-2); } .odkial [aria-pressed='true'] { box-shadow: inset 0 0 0 2px var(--akcent-nad); } .odkial [aria-pressed='true'] :global(svg) { color: var(--akcent-text); } .odkial small { color: var(--text-2); }
  section + section { margin-top: 36px; } section > h2 { margin-bottom: 14px; } .hlava { margin-bottom: 10px; }
  b, small { display: block; } b { font-weight: 680; } small { font-size: 13px; color: var(--text-3); }
  ol { margin: 0; padding: 0; list-style: none; display: grid; gap: 4px; margin-inline: -10px; } ol li { display: flex; align-items: center; gap: 6px; padding-right: 10px; border-radius: 14px; } ol li:hover { background: var(--plocha); }
  .diel { flex: 1; display: grid; grid-template-columns: 176px minmax(0, 1fr); gap: 18px; align-items: center; padding: 10px; border-radius: 14px; } .ukazka { position: relative; display: block; aspect-ratio: 16 / 9; border-radius: var(--r-stred); overflow: hidden; } .text b { font-size: 16px; } .deje { display: block; margin-top: 4px; color: var(--text-2); }
  .hr { position: absolute; inset: 0; margin: auto; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } .diel:hover .hr, .diel:focus-visible .hr { opacity: 1; }
  .akcie { display: flex; } .akcie .tl { opacity: 0; } li:hover .akcie .tl, .akcie .tl:focus-visible, .akcie .je { opacity: 1; } .akcie .je { color: var(--dobre); }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.3); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  .osoba { width: 118px; text-align: center; font-size: 14px; } .osoba span { display: grid; place-items: center; width: 84px; height: 84px; margin: 0 auto 9px; border-radius: 50%; color: #fff; font: 780 26px var(--pismo-titul); } .osoba b { line-height: 1.25; }
  dl { display: flex; flex-wrap: wrap; gap: 8px 38px; margin-top: 14px; } dt { font-size: 13px; color: var(--text-3); } dd { font-weight: 600; }
  .verzie li { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.5fr) minmax(0, 1fr) auto; gap: 22px; align-items: center; padding: 13px 14px 13px 18px; border-radius: 14px; background: var(--plocha); font-size: 14.5px; } .verzie li + li { margin-top: 6px; } .verzie b { font-size: 16px; } .akcie2 { display: flex; gap: 6px; }
  @media (max-width: 1240px) { article::after { background: linear-gradient(90deg, color-mix(in oklab, var(--pozadie) 95%, transparent) 30%, color-mix(in oklab, var(--pozadie) 80%, transparent) 66%, transparent), linear-gradient(transparent 50%, var(--pozadie)); } }
  @media (max-width: 900px) { .verzie li { grid-template-columns: minmax(0, 1fr) auto; } .verzie li > span:nth-child(2), .verzie li > span:nth-child(3) { display: none; } }
  @media (max-width: 760px) { .hlavna { padding-inline: 16px; } .spat { left: 16px; } article::after { background: linear-gradient(transparent, var(--pozadie) 62%); } .diel { grid-template-columns: 112px minmax(0, 1fr); gap: 12px; } .deje { display: none; } }
</style>
