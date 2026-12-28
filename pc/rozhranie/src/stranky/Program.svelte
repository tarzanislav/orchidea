<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, trvanie } from '../lib/slovnik'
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
</script>

<svelte:window onkeydowncapture={klaves} />

<div class="stranka">
  <div class="hlava">
    <h1>TV program</h1>
    {#if ponuka.length > 1}<div class="segment" role="group" aria-label="Zobrazenie">{#each ponuka as [id, n] (id)}<button aria-pressed={zobrazenie === id} onclick={() => (app.zobrazenie = id)}>{n}</button>{/each}</div>{/if}
    <Vyber nazov="Stanice" popis={false} moznosti={skupiny} vybrane={[app.skupinaProgramu]} zmen={(v) => (app.skupinaProgramu = v[0]!)} />
    {#if app.skupinaProgramu === 'Môj program'}<button class="tl tiche ikona" onclick={() => chod('mojprogram')} aria-label="Zostaviť Môj program" title="Zostaviť Môj program"><Ikona meno="nastavenia" v={19} /></button>{/if}
    <span class="volno"></span>
    <div class="ucely" role="group" aria-label="Označovať relácie">{#each UCELY as u (u.id)}<button class="prep" role="switch" aria-checked={oz.rezim === u.id} onclick={() => prepni(u.id)} title={oz.rezim === u.id ? 'Vypnúť označovanie' : 'Zapnúť a poklikať relácie'}><i></i>{u.nazov}{#if oz[u.id].length}<em class="cisla">{oz[u.id].length}</em>{/if}</button>{/each}</div>
  </div>
  <div class="dni"><div class="pilulky">{#each DNI as d (d)}<button class="pilulka" aria-pressed={den === d} onclick={() => (den = d)}>{d}</button>{/each}</div><span class="volno"></span>
    {#if zobrazenie !== 'temy'}<Vyber nazov="Druh" popis={false} vpravo moznosti={[{ id: '', text: 'Všetky druhy' }, ...DRUHY.map(([id, text]) => ({ id, text }))]} vybrane={[druh ?? '']} zmen={(v) => (druh = (v[0] || null) as Druh | null)} />{/if}</div>
  {#if !stlpce.length}<Prazdne ikona="program" nadpis="Môj program je zatiaľ prázdny" text="Vyber si stanice, ktoré naozaj sleduješ, a zoraď ich podľa seba."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => (app.skupinaProgramu = 'Všetky')}>{S.vsetko}</button></Prazdne>
  {:else}{#key app.skupinaProgramu}<Telo {stlpce} {druh} {slovo} />{/key}{/if}
</div>

{#if spolu() || oz.rezim}
  <div class="karta" role="region" aria-label="Označené relácie">
    <div class="info"><h2>{spolu() ? `Označené: ${relacii(spolu())}` : 'Poklikaj relácie, ktoré chceš'}</h2><p class="tlmene">{spolu() ? [oz.stiahnut.length && `${oz.stiahnut.length} na stiahnutie`, oz.pozriet.length && `${oz.pozriet.length} na zhliadnutie`].filter(Boolean).join(', ') : oz.rezim === 'stiahnut' ? 'Čo sa ešte neodvysielalo, stiahne sa po skončení.' : 'Čo už bolo, prehrá sa z archívu, na zvyšok ťa upozorním.'}</p></div>
    <div class="tl-rad">{#if spolu()}<button class="tl" onclick={zrus}>Zrušiť označenie</button><button class="tl hlavne" onclick={potvrd}><Ikona meno="fajka" v={18} />Potvrdiť</button>{:else}<button class="tl" onclick={() => (oz.rezim = null)}>Hotovo</button>{/if}</div>
  </div>
{:else if karta.r}
  {@const { s, r } = karta.r}
  {@const rek = app.ano.reklamy ? reklamy(s, r) : 0}
  <div class="karta" role="dialog" aria-label={r.nazov}>
    <span class="logo" style:background={s.farba}>{s.skratka}</span>
    <div class="info"><h2>{r.nazov}</h2><p class="tlmene cisla">{s.nazov}, {den.toLowerCase()} {cas(r.od)} – {cas(r.do)} ({trvanie(r.do - r.od)}{rek ? `, z toho asi ${trvanie(rek)} reklám` : ''})</p><p>{r.popis}</p></div>
    <div class="tl-rad">
      {#if r.od <= TERAZ}<button class="tl hlavne" onclick={() => hrajStanicu(s)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>
      {#if r.do > TERAZ && TERAZ - r.od > 4 && s.archiv}<button class="tl" onclick={() => { hrajStanicu(s); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button>{/if}
      {:else if app.ano.pripomenutia}<button class="tl hlavne" onclick={() => oznam(`Pripomeniem ti ${r.nazov} päť minút vopred`)}><Ikona meno="zvonec" v={18} />{S.pripomenut}</button>{/if}
      {#if vKinovni(r)}<button class="tl" onclick={() => otvor(vKinovni(r)!, true)}><Ikona meno="film" v={18} />Otvoriť v Kinovni</button>{/if}
      <button class="tl" aria-pressed={vPozriet(s, r)} onclick={() => { prepniPozriet(s.id, r.od); oznam(vPozriet(s, r) ? `${r.nazov}: na zhliadnutie` : `${r.nazov}: odobraté`) }}><Ikona meno={vPozriet(s, r) ? 'fajka' : 'oko'} v={18} />Na zhliadnutie</button>
      <button class="tl" disabled={!s.archiv} onclick={() => stiahniRelaciu(s, r)}><Ikona meno="stiahnut" v={18} />{S.stiahnut}</button>
      <button class="tl tiche ikona" onclick={() => (karta.r = null)} aria-label="Zavrieť"><Ikona meno="x" v={18} /></button>
    </div>
  </div>
{/if}

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 18px !important; }
  .hlava { gap: 10px 12px; margin-bottom: 12px; } .dni { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; } .volno { flex: 1; }
  .ucely { display: flex; gap: 8px; flex-wrap: wrap; } .prep { position: relative; display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 14px 0 8px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); font-weight: 650; font-size: 14.5px; } .prep:hover { background: var(--plocha-2); }
  .prep i { width: 40px; height: 24px; padding: 3px; border-radius: 12px; background: var(--ciara-2); transition: background-color 0.18s; } .prep i::before { content: ''; display: block; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .prep[aria-checked='true'] { background: var(--akcent-jemny); color: var(--akcent-text); box-shadow: inset 0 0 0 2px var(--akcent); } .prep[aria-checked='true'] i { background: var(--akcent); } .prep[aria-checked='true'] i::before { transform: translateX(16px); }
  .prep em { position: absolute; top: -7px; right: -5px; min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/20px var(--pismo); text-align: center; }
  .tl:disabled { opacity: 0.45; cursor: default; }
  .karta { position: sticky; bottom: 14px; z-index: 6; display: flex; align-items: center; gap: 18px; margin: 0 calc(32px + var(--okienko, 0px)) 14px 32px; padding: 16px 18px; border-radius: 16px; background: var(--plocha-2); box-shadow: var(--tien); animation: hore 0.2s var(--plynule); }
  @keyframes hore { from { transform: translateY(12px); opacity: 0; } }
  .logo { flex: none; display: grid; place-items: center; width: 52px; height: 52px; border-radius: 12px; color: #fff; font: 850 18px var(--pismo-titul); } .info { flex: 1; } .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  .karta .tl:not(.hlavne) { background: var(--plocha); }
  @media (max-width: 900px) { .karta { flex-wrap: wrap; margin-inline: 16px; } .info p:last-child { display: none; } .hlava .volno { display: none; } }
</style>
