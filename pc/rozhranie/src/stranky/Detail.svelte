<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import DetailTitulu from '../komponenty/DetailTitulu.svelte'
  import Diely, { type Diel } from '../komponenty/Diely.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Tvorcovia from '../komponenty/Tvorcovia.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, velkost } from '../lib/slovnik'
  import { app, hrajDiel, hrajStanicu, hrajTitul, modul, oznam, prepniChcem, prepniOblubene, prepniPozrete, spat, stiahni, stiahniTitul } from '../lib/stav.svelte'
  import { TERAZ, cas, diely, podrobnosti, stanice, tituly, type Titul } from '../lib/udaje'
  let { t }: { t: Titul } = $props()
  // svelte-ignore state_referenced_locally – detail sa pri inom titule vytvorí nanovo
  let seria = $state(t.sezony && t.sezony > 1 ? 2 : 1)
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
  const autoTit = $derived(autoZvuk.startsWith('pôvodný') ? 'české' : 'vypnuté')
  const popisDielu = ['Vlak odchádza o hodinu skôr a nikto nevie prečo.', 'V kupé ostal len kabát a lístok bez dátumu.', 'Ema nájde v archíve dve mapy tej istej trate.', 'Pasažier, ktorého nikto nevidel nastúpiť, chce vystúpiť.', 'Uprostred tunela zhasnú svetlá aj rádio.', 'List bez adresy sa vráti po dvadsiatich rokoch.', 'Zastávka na znamenie, ktorú nikto nedal.', 'Na konečnej čaká niekto, kto tam nemal byť.']
  const videl = (i: number) => (videne.includes(`${seria}-${i}`) ? 1 : t.priebeh || t.sezony! > 1 ? (seria < 2 ? 1 : seria > 2 ? 0 : (diely[i]![2] as number)) : 0)
  function prepniDiel(i: number) { const k = `${seria}-${i}`; videne = videne.includes(k) ? videne.filter((x) => x !== k) : [...videne, k] }
</script>

{#snippet kresba()}<Obraz scena={t.scena} paleta={t.paleta} />{/snippet}
{#snippet popis()}{t.popis}{/snippet}
{#snippet akcie()}
      <button class="tl hlavne velke" onclick={() => hrajTitul(t)}><Ikona meno="hrat" />{t.priebeh ? (t.diel ? `Pokračovať, ${t.diel}` : `Pokračovať, zostáva ${t.zostava}`) : S.prehrat}</button>
      {#if t.priebeh}<button class="tl velke" onclick={() => hrajTitul(t, true)}>{S.odZaciatku}</button>{/if}
      <button class="tl velke" onclick={() => stiahniTitul(t)}><Ikona meno="stiahnut" />{S.stiahnut}</button>
      <button class="tl ikona velke" aria-pressed={app.pozrete.includes(t.id)} onclick={() => prepniPozrete(t.id)} aria-label="Pozreté" title={app.pozrete.includes(t.id) ? 'Označiť ako nepozreté' : 'Označiť ako pozreté'}><Ikona meno={app.pozrete.includes(t.id) ? 'fajka' : 'oko'} /></button>
      <button class="tl ikona velke" aria-pressed={app.oblubeneTituly.includes(t.id)} onclick={() => prepniOblubene(t.id)} aria-label="Obľúbené" title={app.oblubeneTituly.includes(t.id) ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={app.oblubeneTituly.includes(t.id) ? 'plna' : 'hviezda'} /></button>
      <button class="tl ikona velke" aria-pressed={app.chcem.includes(t.id)} onclick={() => prepniChcem(t.id)} aria-label="Chcem vidieť" title={app.chcem.includes(t.id) ? 'Odobrať z Chcem vidieť' : 'Pridať do Chcem vidieť'}><Ikona meno={app.chcem.includes(t.id) ? 'zalozkaplna' : 'zalozka'} /></button>
      {#if modul() === 'kinovna'}<span class="zoz"><button class="tl ikona velke" aria-expanded={doZoznamu} onclick={() => (doZoznamu = !doZoznamu)} aria-label="Pridať do zoznamu" title="Pridať do zoznamu"><Ikona meno="doZoznamu" /></button>
        {#if doZoznamu}<span class="mz" role="group" aria-label="Pridať do zoznamu">{#each app.zoznamy as z (z.nazov)}{@const je = z.tituly.includes(t.id)}<button aria-pressed={je} onclick={() => (z.tituly = je ? z.tituly.filter((x) => x !== t.id) : [...z.tituly, t.id])}><i><Ikona meno="fajka" v={15} /></i>{z.nazov}</button>{/each}</span>{/if}</span>{/if}
{/snippet}
{#snippet volby()}
    <div class="volby">
      <Vyber nazov="Verzia" moznosti={[{ id: 'auto', text: `Automaticky, ${p.verzie[0]!.nazov}`, pod: 'Podľa rýchlosti linky' }, ...p.verzie.map((v) => ({ id: v.nazov, text: v.nazov, pod: `${v.kvalita}, ${velkost(v.gb)}` }))]} vybrane={[verzia]} zmen={(v) => (verzia = v[0]!)} />
      <Vyber nazov="Zvuk" moznosti={[{ id: 'auto', text: `Automaticky, ${male(jazyk(autoZvuk))}`, pod: 'Poradie jazykov je v Nastaveniach' }, ...t.zvuk.map((z) => ({ id: z, text: jazyk(z) }))]} vybrane={[zvuk]} zmen={(v) => (zvuk = v[0]!)} />
      <Vyber nazov="Titulky" moznosti={[{ id: 'auto', text: `Automaticky, ${autoTit}`, pod: 'Len k cudziemu zvuku' }, { id: 'vypnuté', text: 'Vypnuté' }, ...t.titulky.map((z) => ({ id: z, text: jazykT(z) }))]} vybrane={[tit]} zmen={(v) => (tit = v[0]!)} />
    </div>
    {#if vTv}<div class="odkial">
      <button onclick={() => vTv.r.od <= TERAZ ? hrajStanicu(vTv.s) : oznam(`Pripomeniem ti ${t.nazov} päť minút vopred`)}><Ikona meno={vTv.r.od <= TERAZ ? 'ziva' : 'zvonec'} v={18} /><span><b>{vTv.s.nazov}</b><small>{vTv.r.od <= TERAZ ? `práve beží, do ${cas(vTv.r.do)}` : `dnes o ${cas(vTv.r.od)}`}</small></span></button>
    </div>{/if}
{/snippet}
{#snippet ukazka(_: Diel, i: number)}<Obraz scena={t.scena} paleta={t.paleta} semienko={i + 5} />{/snippet}

<DetailTitulu obraz={kresba} prelet={!app.prelet} {spat} nazov={t.nazov} povodny={p.original} hodnotenie={t.hodnotenie} udaje={[String(t.rok), t.dlzka, t.zaner.join(', '), p.krajina, p.vek]} {popis} {akcie} {volby}>
  {#if t.druh === 'serial'}
    <Diely serie={Array.from({ length: t.sezony! }, (_, i) => ({ id: i + 1, text: `${i + 1}. séria` }))} {seria} vyber={(n) => (seria = n)} obraz={ukazka}
      diely={diely.map(([nazov, dlzka], i) => { const v = videl(i); return { id: nazov, cislo: i + 1, nazov, udaj: `${dlzka}${v > 0 && v < 1 ? ', rozpozerané' : ''}`, opis: popisDielu[i], podiel: v, pozrete: v === 1 } })}
      hraj={(d, i) => hrajDiel(t, seria, i, d.podiel === 1 ? 0 : d.podiel)} oznac={(_, i) => prepniDiel(i)}
      stiahni={(d, i) => stiahni({ nazov: `${t.nazov}, ${seria}. séria, ${i + 1}. diel`, pod: `${d.nazov} · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: 2.4 })}
      vsetko={{ ide: true, urob: () => stiahni({ nazov: `${t.nazov}, ${seria}. séria`, pod: `${diely.length} dielov · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: 18.9 }) }}
      vsetky={() => { videne = [...new Set([...videne, ...diely.map((_, i) => `${seria}-${i}`)])]; oznam(`${seria}. séria je označená ako pozretá`) }} />
  {/if}
  <Tvorcovia herci={p.herci.map(([meno, postava]) => ({ meno, postava }))} ludia={[['Réžia', p.rezia], ['Scenár', p.scenar], ['Hudba', p.hudba], ['Kamera', p.kamera]]} />
  {#if t.druh === 'film'}
    <section>
      <h2>Verzie</h2>
      <ul class="verzie">{#each p.verzie as v (v.nazov)}
        <li><span><b>{v.nazov}</b><small>{v.kvalita} · {velkost(v.gb)} · {v.subor}</small></span><span><small>Zvuk</small>{v.zvuk.map(jazyk).join(', ')}</span><span><small>Titulky</small>{v.titulky.map(jazykT).join(', ')}</span>
          <span class="akcie2"><button class="tl" onclick={() => hrajTitul(t)}><Ikona meno="hrat" v={18} />{S.prehrat}</button><button class="tl ikona" onclick={() => stiahniTitul(t)} aria-label={`Stiahnuť verziu ${v.nazov}`} title={S.stiahnut}><Ikona meno="stiahnut" v={18} /></button></span></li>{/each}</ul>
    </section>
  {/if}
  <section><h2>Podobné</h2><div class="rad">{#each podobne as x (x.id)}<Plagat t={x} sirka={150} />{/each}</div></section>
</DetailTitulu>

<style>
  .zoz { position: relative; } .mz { position: absolute; top: calc(100% + 6px); left: 0; z-index: 20; display: grid; min-width: 220px; padding: 6px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); } .mz button { display: flex; align-items: center; gap: 10px; min-height: 38px; padding: 0 14px 0 10px; border-radius: 9px; font-weight: 600; white-space: nowrap; } .mz button:hover { background: var(--plocha-2); } .mz i { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 6px; color: transparent; box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .mz [aria-pressed='true'] i { background: var(--akcent); color: var(--na-akcente); box-shadow: none; }
  .odkial { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; } .odkial button { display: flex; align-items: center; gap: 11px; padding: 9px 16px 9px 13px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); } .odkial button:hover { background: var(--plocha-2); } .odkial small { color: var(--text-2); }
  .verzie li { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.5fr) minmax(0, 1fr) auto; gap: 22px; align-items: center; padding: 13px 14px 13px 18px; border-radius: 14px; background: var(--plocha); font-size: 14.5px; } .verzie li + li { margin-top: 6px; } .verzie b { font-size: 16px; } .akcie2 { display: flex; gap: 6px; }
  .volby { display: flex; gap: 8px; flex-wrap: wrap; } h2 { margin-bottom: 14px; }
  b, small { display: block; } b { font-weight: 680; } small { font-size: 13px; color: var(--text-3); }
  @media (max-width: 900px) { .verzie li { grid-template-columns: minmax(0, 1fr) auto; } .verzie li > span:nth-child(2), .verzie li > span:nth-child(3) { display: none; } }
</style>
