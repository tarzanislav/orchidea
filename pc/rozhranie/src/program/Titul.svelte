<script lang="ts">
  /* Podrobnosti filmu alebo seriálu. Názov a plagát sú hneď zo zoznamu, ostatné donesie program. */
  import { untrack } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import { trvanie } from '../lib/slovnik'
  import { prikaz, type VodDetail, type VodDiel, type VodPodrobne, type VodPozadie, type VodTitul } from './most'
  import { app, oznam, urob, vKinovni } from './stav.svelte'
  import { plagaty, vod } from './vod.svelte'
  let { zaklad, spat }: { zaklad: VodTitul; spat: () => void } = $props()
  let p = $state<VodPodrobne | null>(null), chyba = $state(''), vybrana = $state<number | null>(null), pozadie = $state('')
  const t = $derived<VodTitul>(p ?? zaklad)
  const serial = $derived(t.druh === 'serial')
  const minuty = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
  /* Otvorí sa séria, v ktorej človek skončil; inak prvá. */
  const seria = $derived(p?.serie.find((s) => s.cislo === vybrana) ?? p?.serie.find((s) => s.diely.some((d) => !d.pozrete)) ?? p?.serie[0])
  const udaje = $derived([t.rok, p?.dlzka_s && !serial ? minuty(p.dlzka_s) : null, serial && p ? pocetSerii(p.serie.length) : null, t.zaner, p?.krajina].filter(Boolean) as string[])
  function pocetSerii(n: number) { return `${n} ${n === 1 ? 'séria' : n > 1 && n < 5 ? 'série' : 'sérií'}` }
  let caka = false
  async function nacitaj(znova = false) {
    chyba = ''
    try {
      const o = await prikaz<VodDetail>('vod_detail', { kluc: zaklad.kluc, znova })
      caka = o.nacitava
      if (o.nacitava) return
      p = o
      if (!p.pozadie || pozadie) return
      const q = await prikaz<VodPozadie>('vod_pozadie', { kluc: zaklad.kluc })
      pozadie = q.obrazok ?? ''
      caka = q.nacitava
    } catch (e) { chyba = (e as Error).message; caka = false }
  }
  /* Každá udalosť programu obnoví sťahovanie; podľa toho sa dopýta na to, čo ešte neprišlo. */
  $effect(() => { void app.stahovanie; untrack(() => { if (caka) void nacitaj() }) })
  const odtlacok = $derived(JSON.stringify([app.stahovanie?.navrh.map((x) => x.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav])]))
  $effect(() => { void odtlacok; untrack(() => void nacitaj()) })
  $effect(() => { const k = [...(t.plagat ? [t.kluc] : []), ...(seria?.diely.filter((d) => d.obrazok).map((d) => d.kluc) ?? [])]; untrack(() => void plagaty(k)) })
  async function oznac(kluc: string, co: 'pozrete' | 'oblubene' | 'chcem', ano: boolean) { await urob('vod_oznac', { kluc, co, ano }); await nacitaj() }
  async function stiahni(kluc: string, ano: boolean, meno: string) { await urob('vod_stiahni', { kluc, ano }); oznam(ano ? `${meno}: pridané do Na stiahnutie` : `${meno}: odobraté`) }
  const farba = $derived.by(() => { let h = 0; for (const c of t.nazov) h = (h * 31 + c.codePointAt(0)!) % 360; return h })
  const cakaju = $derived(seria?.diely.filter((d) => d.stav === 'nic' && !d.stiahnute) ?? [])
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape') spat() }} onmouseup={(e) => { if (e.button === 3) { e.preventDefault(); spat() } }} />

{#snippet tlacidlo(x: VodTitul | VodDiel, meno: string)}
  {#if x.stav === 'uloha'}<button class="tl velke" onclick={() => (app.stranka = 'stahovanie')}><Ikona meno="stiahnut" />{x.popis ?? 'Sťahuje sa'}</button>
  {:else}<button class="tl velke" class:hlavne={x.stav === 'nic'} onclick={() => stiahni(x.kluc, x.stav === 'nic', meno)}><Ikona meno={x.stav === 'front' ? 'x' : 'stiahnut'} />{x.stav === 'front' ? 'Odobrať z Na stiahnutie' : x.stiahnute ? 'Stiahnuť znova' : 'Stiahnuť'}</button>{/if}
{/snippet}
{#snippet prepinac(co: 'pozrete' | 'oblubene' | 'chcem', ano: boolean, meno: string, title: string, ikona: 'fajka' | 'oko' | 'plna' | 'hviezda' | 'zalozka' | 'zalozkaplna')}<button class="tl ikona velke" aria-pressed={ano} onclick={() => oznac(t.kluc, co, !ano)} aria-label={meno} {title}><Ikona meno={ikona} /></button>{/snippet}

<div class="titul posuv">
  {#if pozadie}<img class="pozadie" src={pozadie} alt="" />{/if}
  <article class:s-pozadim={!!pozadie}>
    <button class="tl spat" onclick={spat}><Ikona meno="vlavo" v={18} />Späť</button>
    <div class="hore">
      <div class="plagat" style:--h={farba}>{#if vod.plagaty[t.kluc]}<img src={vod.plagaty[t.kluc]} alt="" />{:else}<span>{t.nazov}</span>{/if}</div>
      <div class="info">
        <h1>{t.nazov}</h1>
        {#if p?.povodny && p.povodny !== t.nazov}<p class="orig">{p.povodny}</p>{/if}
        <p class="udaje">{#if t.hodnotenie}<span class="hv"><Ikona meno="plna" v={17} />{t.hodnotenie.toLocaleString('sk', { maximumFractionDigits: 1 })}</span>{/if}{#each udaje as u (u)}<span>{u}</span>{/each}</p>
        {#if t.kinovna}<p class="mam"><Ikona meno="film" v={17} />{vKinovni(t.kinovna)}</p>{/if}
        {#if chyba && !p}<p class="zle">{chyba} <button class="odkaz" onclick={() => nacitaj(true)}>Skúsiť znova</button></p>{:else if !p}<p class="popis bezi">Načítavam podrobnosti …</p>{:else if p.opis}<p class="popis">{p.opis}</p>{:else}<p class="popis tlmene">Opis k tomuto titulu zdroj nemá.</p>{/if}
        <div class="tl-rad">
          {#if !serial}{@render tlacidlo(t, t.nazov)}{/if}
          {@render prepinac('pozrete', t.pozrete, 'Pozreté', t.pozrete ? 'Označiť ako nepozreté' : 'Označiť ako pozreté', t.pozrete ? 'fajka' : 'oko')}
          {@render prepinac('oblubene', t.oblubene, 'Obľúbené', t.oblubene ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným', t.oblubene ? 'plna' : 'hviezda')}
          {@render prepinac('chcem', t.chcem, 'Chcem vidieť', t.chcem ? 'Odobrať z Chcem vidieť' : 'Pridať do Chcem vidieť', t.chcem ? 'zalozkaplna' : 'zalozka')}
        </div>
        {#if !serial}<p class="male tlmene">Zvuk a titulky vyberieš v Na stiahnutie, sťahovať sa začne, až keď to potvrdíš.</p>{/if}
        {#if p && (p.rezia || p.herci.length)}<dl>{#if p.rezia}<div><dt>Réžia</dt><dd>{p.rezia}</dd></div>{/if}{#if p.herci.length}<div><dt>Hrajú</dt><dd>{p.herci.slice(0, 8).join(', ')}</dd></div>{/if}</dl>{/if}
      </div>
    </div>

    {#if serial && p && !p.serie.length}<p class="tlmene ziadne">Zdroj k tomuto seriálu nemá žiadne diely.</p>{/if}
    {#if serial && seria}
      <section>
        <div class="hlava"><h2>Diely</h2><div class="pilulky">{#each p!.serie as s (s.cislo)}<button class="pilulka" aria-pressed={s.cislo === seria.cislo} onclick={() => (vybrana = s.cislo)}>{s.cislo ? `${s.cislo}. séria` : 'Špeciály'}</button>{/each}</div><span class="volno"></span>
          <button class="tl" disabled={!cakaju.length} onclick={() => stiahni(seria.kluc, true, `${t.nazov}, ${seria.cislo ? `${seria.cislo}. séria` : 'špeciály'}`)}><Ikona meno="stiahnut" v={18} />Stiahnuť sériu</button></div>
        <ol>{#each seria.diely as d (d.kluc)}
          <li class:videny={d.pozrete}>
            {#if d.obrazok && vod.plagaty[d.kluc]}<img src={vod.plagaty[d.kluc]} alt="" />{:else}<span class="cislo cisla" style:--h={farba}>{d.cislo}</span>{/if}
            <div class="co"><b>{d.cislo}. {d.nazov ?? 'diel'}</b><small class="cisla">{[d.dlzka_s ? minuty(d.dlzka_s) : '', d.stav === 'front' ? 'na stiahnutie' : d.stav === 'uloha' ? (d.popis ?? 'sťahuje sa') : d.stiahnute ? 'stiahnuté' : '', d.rozpozerane ? 'rozpozerané' : ''].filter(Boolean).join(' · ')}</small>{#if d.opis}<p>{d.opis}</p>{/if}{#if d.rozpozerane}<span class="priebeh"><i style:width={`${d.rozpozerane * 100}%`}></i></span>{/if}</div>
            <button class="tl ikona" aria-pressed={d.stav === 'front'} disabled={d.stav === 'uloha'} onclick={() => stiahni(d.kluc, d.stav === 'nic', `${d.cislo}. diel`)} aria-label={`${d.stav === 'front' ? 'Odobrať' : 'Stiahnuť'} ${d.cislo}. diel`} title={d.stav === 'front' ? 'Odobrať z Na stiahnutie' : d.stiahnute ? 'Stiahnuť znova' : 'Stiahnuť diel'}><Ikona meno={d.stav === 'front' ? 'fajka' : 'stiahnut'} v={19} /></button>
            <button class="tl tiche ikona videl" aria-pressed={d.pozrete} onclick={() => oznac(d.kluc, 'pozrete', !d.pozrete)} aria-label={`${d.cislo}. diel pozretý`} title={d.pozrete ? 'Označiť ako nepozreté' : 'Označiť ako pozreté'}><Ikona meno={d.pozrete ? 'fajka' : 'oko'} v={19} /></button>
          </li>{/each}</ol>
      </section>
    {/if}
  </article>
</div>

<style>
  .titul { position: relative; min-width: 0; height: 100%; } .pozadie { position: absolute; right: 0; top: 0; width: min(900px, 74%); aspect-ratio: 16 / 9; object-fit: cover; mask-image: linear-gradient(90deg, transparent 4%, #000 60%), linear-gradient(#000 45%, transparent 96%); mask-composite: intersect; }
  article { position: relative; padding: 16px 28px 40px; } .s-pozadim .hore { padding-top: 60px; } .spat { margin-bottom: 18px; background: var(--panel); }
  .hore { display: grid; grid-template-columns: 236px minmax(0, 1fr); align-items: start; gap: 30px; }
  .plagat { aspect-ratio: 2 / 3; border-radius: 16px; overflow: hidden; background: linear-gradient(160deg, oklch(48% 0.1 var(--h)), oklch(30% 0.07 calc(var(--h) + 40))); box-shadow: var(--tien); } .plagat img { width: 100%; height: 100%; object-fit: cover; } .plagat span { display: grid; place-content: center; height: 100%; padding: 18px; color: #fff; font: 800 23px/1.15 var(--pismo-titul); text-align: center; text-wrap: balance; }
  .info { padding: 18px 22px 20px; border-radius: 18px; background: var(--plocha); user-select: text; } h1 { font-size: clamp(26px, 2.8vw, 40px); font-weight: 850; line-height: 1.08; text-wrap: balance; } .orig { margin-top: 4px; color: var(--text-2); font-weight: 550; }
  .udaje { display: flex; flex-wrap: wrap; gap: 4px 18px; margin: 12px 0; font-weight: 600; } .hv { display: inline-flex; align-items: center; gap: 6px; } .hv :global(svg) { color: var(--zlata); } .mam { display: flex; align-items: center; gap: 7px; margin-bottom: 10px; font-weight: 700; color: var(--dobre); }
  .popis { max-width: 70ch; font-size: 16px; line-height: 1.55; } .bezi { color: var(--text-2); animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
  .tl-rad { display: flex; flex-wrap: wrap; gap: 8px; margin: 18px 0 10px; } dl { display: grid; gap: 6px; margin-top: 14px; } dl div { display: grid; grid-template-columns: 62px minmax(0, 1fr); } dt { color: var(--text-2); } dd { margin: 0; font-weight: 600; }
  section { margin-top: 28px; } .hlava { display: flex; align-items: center; gap: 14px; margin-bottom: 12px; } .volno { flex: 1; } .pilulky { display: flex; flex-wrap: wrap; gap: 5px; } .hlava .tl { flex: none; } .tl:disabled { opacity: 0.45; cursor: default; } .ziadne { margin-top: 24px; }
  ol { margin: 0; padding: 6px; list-style: none; border-radius: 18px; background: var(--plocha); } li { display: flex; align-items: center; gap: 16px; padding: 9px 10px; border-radius: 13px; } li:hover { background: var(--plocha-2); } li + li { box-shadow: 0 -1px 0 var(--ciara); }
  li img, .cislo { flex: none; width: 128px; aspect-ratio: 16 / 9; border-radius: 9px; object-fit: cover; } .cislo { display: grid; place-items: center; width: 56px; aspect-ratio: 1; background: oklch(44% 0.09 var(--h)); color: #fff; font: 820 20px var(--pismo-titul); }
  .co { flex: 1; min-width: 0; user-select: text; } .co b, .co small { display: block; } .co b { font-weight: 680; font-size: 15.5px; } .co small { font-size: 13.5px; color: var(--text-2); } .co p { display: -webkit-box; max-width: 90ch; margin-top: 3px; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-size: 14px; color: var(--text-2); }
  .videl[aria-pressed='true'] { color: var(--dobre); } .priebeh { display: block; width: 180px; height: 4px; margin-top: 6px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); } .priebeh i { display: block; height: 100%; background: var(--akcent); }
  @media (max-width: 1000px) { .hore { grid-template-columns: 150px minmax(0, 1fr); gap: 18px; } }
</style>
