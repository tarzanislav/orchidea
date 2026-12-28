<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, dniArchivu, trvanie } from '../lib/slovnik'
  import { app, chod, hrajStanicu, otvor, oznam, prepniPozriet, staniceSkupiny } from '../lib/stav.svelte'
  import { UCELY, karta, oz, potvrd, relacii, spolu, stiahniRelaciu, vPozriet, zrus, type Ucel } from '../lib/oznacovanie.svelte'
  import { TERAZ, cas, reklamy, skupiny, tituly, vZdroji, type Druh, type Relacia } from '../lib/udaje'
  import Stlpce from './program/Stlpce.svelte'
  import Temy from './program/Temy.svelte'
  import Zoznam from './program/Zoznam.svelte'
  const DNI = ['Včera', 'Dnes', 'Utorok', 'Streda', 'Štvrtok', 'Piatok', 'Sobota']
  const DRUHY: [Druh, string, string][] = [['film', 'Filmy', 'film'], ['serial', 'Seriály', 'seriál'], ['dokument', 'Dokumenty', 'dokument'], ['sport', 'Šport', 'šport'], ['deti', 'Pre deti', 'pre deti'], ['sprava', 'Spravodajstvo', 'spravodajstvo'], ['zabava', 'Zábava', 'zábava']]
  const slovo = Object.fromEntries(DRUHY.map(([d, , s]) => [d, s])) as Record<Druh, string>
  const ZOBRAZENIA = [['stlpce', 'Stĺpce', Stlpce], ['temy', 'Témy', Temy], ['zoznam', 'Zoznam', Zoznam]] as const
  const ponuka = $derived(ZOBRAZENIA.filter(([id]) => id === 'stlpce' || app.ano[id]))
  const [zobrazenie, , Telo] = $derived(ponuka.find(([id]) => id === app.zobrazenie) ?? ponuka[0]!)
  let den = $state('Dnes')
  let druh = $state<Druh | null>(null)
  const stlpce = $derived(staniceSkupiny(app.skupinaProgramu))
  const vKinovni = (r: Relacia) => (app.ano.kinovna ? tituly.find((t) => t.nazov === r.nazov && vZdroji(t, 'Kinovna')) : undefined)
  function prepni(u: Ucel) { oz.rezim = oz.rezim === u ? null : u; karta.r = null }
  function klaves(e: KeyboardEvent) { if (e.key === 'Escape' && !app.velky && !app.hladanie && (oz.rezim || karta.r)) { oz.rezim = null; karta.r = null; e.stopImmediatePropagation() } }
  $effect(() => () => { oz.rezim = null; karta.r = null })
  /** Karta relácie sa otvorí vedľa nej: vpravo, a keď tam nie je miesto, vľavo. Vždy je celá v okne. */
  function umiestni(n: HTMLElement, pri: DOMRect) {
    const daj = (p: DOMRect) => {
      const o = (n.closest('.ramec') ?? document.documentElement).getBoundingClientRect(), v = n.getBoundingClientRect()
      const vpravo = p.right + 8 + v.width < o.right - 8
      n.style.left = `${Math.max(8, vpravo ? p.right + 8 - o.left : p.left - v.width - 8 - o.left)}px`
      n.style.top = `${Math.max(8, Math.min(p.top - o.top, o.height - v.height - 12))}px`
    }
    daj(pri)
    return { update: (p: DOMRect) => daj(p) }
  }
</script>

<svelte:window onkeydowncapture={klaves} onresize={() => (karta.r = null)} onpointerdown={(e) => { if (karta.r && !(e.target as HTMLElement).closest('.karta, [aria-pressed]:not(.pilulka), [data-druh]')) karta.r = null }} />

{#snippet dni()}<div class="pilulky dni">{#each DNI as d (d)}<button class="pilulka" aria-pressed={den === d} onclick={() => (den = d)}>{d}</button>{/each}</div><div class="denV"><Vyber nazov="Deň" popis={false} moznosti={DNI} vybrane={[den]} zmen={(v) => (den = v[0]!)} /></div>{/snippet}
{#snippet druhy()}<Vyber nazov="Druh" popis={false} vpravo moznosti={[{ id: '', text: 'Všetky druhy' }, ...DRUHY.map(([id, text]) => ({ id, text }))]} vybrane={[druh ?? '']} zmen={(v) => (druh = (v[0] || null) as Druh | null)} />{/snippet}

<!-- Hore sú len dva riadky ovládania, aby programu ostalo čo najviac miesta. Označené sa potvrdzuje tiež hore, nič nepláva cez program. -->
<div class="stranka">
  <h1 class="skryte">TV program</h1>
  <div class="hlava">
    {#if ponuka.length > 1}<div class="segment" role="group" aria-label="Zobrazenie">{#each ponuka as [id, n] (id)}<button aria-pressed={zobrazenie === id} onclick={() => (app.zobrazenie = id)}>{n}</button>{/each}</div>{/if}
    <div class="stanice">
      <Vyber nazov="Stanice" moznosti={skupiny} vybrane={[app.skupinaProgramu]} zmen={(v) => (app.skupinaProgramu = v[0]!)} />
    {#if app.skupinaProgramu === 'Môj program'}<button class="tl tiche" onclick={() => chod('mojprogram')}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}
    </div>
    <span class="volno"></span>
    {#if spolu()}<button class="tl tiche ikona" onclick={zrus} aria-label="Zrušiť označenie" title="Zrušiť označenie"><Ikona meno="x" v={18} /></button><button class="tl hlavne" onclick={potvrd}><Ikona meno="fajka" v={18} />Potvrdiť {spolu()}<span class="dlhe">{relacii(spolu()).replace(/^\S+\s/, '')}</span></button>{/if}
    <div class="ucely" role="group" aria-label="Označovať relácie">{#each UCELY as u (u.id)}<button class="prep" role="switch" aria-checked={oz.rezim === u.id} onclick={() => prepni(u.id)} title={oz.rezim === u.id ? 'Vypnúť označovanie' : u.id === 'stiahnut' ? 'Zapni a poklikaj relácie. Čo sa ešte neodvysielalo, stiahne sa po skončení.' : 'Zapni a poklikaj relácie. Čo už bolo, prehrá sa z archívu, na zvyšok ťa upozorním.'}><i></i>{u.nazov}{#if oz[u.id].length}<em class="cisla">{oz[u.id].length}</em>{/if}</button>{/each}</div>
  </div>
  {#if !stlpce.length}<Prazdne ikona="program" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Vyber si stanice, ktoré naozaj sleduješ, a zoraď ich podľa seba."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => (app.skupinaProgramu = 'Všetky')}>{S.vsetko}</button></Prazdne>
  {:else}{#key app.skupinaProgramu}<Telo {stlpce} {druh} {slovo} {dni} {druhy} />{/key}{/if}
</div>

{#if karta.r}
  {@const { s, r, pri } = karta.r}
  {@const rek = app.ano.reklamy ? reklamy(s, r) : 0}
  <div class="karta" role="dialog" aria-label={r.nazov} use:umiestni={pri}>
    <div class="nad"><span class="logo" style:background={s.farba}>{s.skratka}</span><div><h2>{r.nazov}</h2><p class="cisla">{s.nazov}, {den.toLowerCase()} {cas(r.od)} – {cas(r.do)}</p></div><button class="tl tiche ikona" onclick={() => (karta.r = null)} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div>
    <p>{r.popis}</p><p class="tlmene male">{trvanie(r.do - r.od)}{rek ? `, z toho asi ${trvanie(rek)} reklám` : ''} · {s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}</p>
    <div class="tl-rad">
      {#if r.od <= TERAZ && (s.archiv || r.do > TERAZ)}<button class="tl hlavne" onclick={() => hrajStanicu(s)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>
      {#if r.do > TERAZ && TERAZ - r.od > 4 && s.archiv}<button class="tl" onclick={() => { hrajStanicu(s); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button>{/if}
      {:else if r.od > TERAZ && app.ano.pripomenutia}<button class="tl hlavne" onclick={() => oznam(`Pripomeniem ti ${r.nazov} päť minút vopred`)}><Ikona meno="zvonec" v={18} />{S.pripomenut}</button>{/if}
      <button class="tl" disabled={!s.archiv} onclick={() => stiahniRelaciu(s, r)}><Ikona meno="stiahnut" v={18} />{S.stiahnut}</button>
      <button class="tl" aria-pressed={vPozriet(s, r)} onclick={() => { prepniPozriet(s.id, r.od); oznam(vPozriet(s, r) ? `${r.nazov}: na zhliadnutie` : `${r.nazov}: odobraté`) }}><Ikona meno={vPozriet(s, r) ? 'fajka' : 'oko'} v={18} />Na zhliadnutie</button>
      {#if vKinovni(r)}<button class="tl" onclick={() => otvor(vKinovni(r)!, true)}><Ikona meno="film" v={18} />Otvoriť v Kinovni</button>{/if}
    </div>
  </div>
{/if}

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 18px !important; }
  .stranka { padding-top: 16px; } .hlava { gap: 8px 10px; margin-bottom: 10px; } .volno { flex: 1; } .dni { flex: none; gap: 4px; } .dni .pilulka { padding: 0 11px; } .stanice { display: flex; gap: 8px; } .denV { display: none; } /* V užšom okne sa skupina vyberá v ľavom paneli, kde je tiež. */
  @media (min-width: 641px) and (max-width: 1430px) { .stanice { display: none; } }
  @media (max-width: 1060px) { .dlhe { display: none; } }
  @media (max-width: 1390px) { .dni { display: none; } .denV { display: block; } }
  .ucely { display: flex; gap: 8px; flex-wrap: wrap; } .prep { position: relative; display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 14px 0 8px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); font-weight: 650; font-size: 14.5px; } .prep:hover { background: var(--plocha-2); }
  .prep i { width: 40px; height: 24px; padding: 3px; border-radius: 12px; background: var(--ciara-2); transition: background-color 0.18s; } .prep i::before { content: ''; display: block; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .prep[aria-checked='true'] { background: var(--akcent-jemny); color: var(--akcent-text); box-shadow: inset 0 0 0 2px var(--akcent); } .prep[aria-checked='true'] i { background: var(--akcent); } .prep[aria-checked='true'] i::before { transform: translateX(16px); }
  .prep em { position: absolute; top: -7px; right: -5px; min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/20px var(--pismo); text-align: center; }
  .tl:disabled { opacity: 0.45; cursor: default; }
  .karta { position: fixed; z-index: 25; width: 392px; max-width: calc(100% - 16px); padding: 16px; border-radius: 18px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara-2); animation: dnu 0.14s var(--plynule); } @keyframes dnu { from { opacity: 0; transform: scale(0.98); } }
  .nad { display: flex; align-items: flex-start; gap: 13px; margin-bottom: 10px; } .nad > div { flex: 1; } .nad p { color: var(--text-2); font-size: 14px; } .karta > .male { margin-top: 6px; }
  .logo { flex: none; display: grid; place-items: center; width: 46px; height: 46px; border-radius: 11px; color: #fff; font: 850 16px var(--pismo-titul); } .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 14px; }
</style>
