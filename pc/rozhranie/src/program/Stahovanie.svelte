<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kvet from '../komponenty/Kvet.svelte'
  import Stiahnute from '../komponenty/stiahnute/Stiahnute.svelte'
  import type { Hotova } from '../komponenty/stiahnute/stiahnute'
  import { tok, trvanie, velkost } from '../lib/slovnik'
  import BezIptv from './BezIptv.svelte'
  import Front from './Front.svelte'
  import { hra } from './hra.svelte'
  import type { StiahnutySubor, Uloha } from './most'
  import Orezat from './Orezat.svelte'
  import { orezanie } from './orezanie.svelte'
  import { app, kedy, riadok, urob } from './stav.svelte'
  const ulohy = $derived(app.stahovanie?.ulohy ?? [])
  const bezia = $derived(ulohy.filter((u) => u.stav !== 'hotova'))
  const idu = $derived(bezia.filter((u) => u.stav === 'bezi' || u.stav === 'caka')), stoja = $derived(bezia.filter((u) => u.stav === 'pozastavena'))
  const rychlost = $derived(ulohy.reduce((a, u) => a + (u.stav === 'bezi' ? u.bajtov_s : 0), 0))
  const gb = (b: number) => (b < 1e9 ? `${Math.round(b / 1e6)} MB` : velkost(b / 1e9))
  let otvorena = $state<number | null>(null)
  function stav(u: Uloha): string {
    if (u.stav === 'caka') return app.stahovanie?.caka_na_prehravac ? 'Čaká, kým sa pozerá, potom bude pokračovať samo' : 'Čaká v poradí'
    if (u.stav === 'pozastavena') return `Pozastavené${u.bajtov ? `, stiahnuté ${gb(u.bajtov)}` : ''}`
    if (u.stav === 'chyba') return u.chyba ?? 'Nepodarilo sa stiahnuť'
    if (!u.bajtov) return 'Pripájam sa …'
    const celkom = u.podiel ? u.bajtov / u.podiel : 0, s = celkom && u.bajtov_s ? (celkom - u.bajtov) / u.bajtov_s : 0
    return [celkom ? `${gb(u.bajtov)} z ${gb(celkom)}` : `Stiahnuté ${gb(u.bajtov)}`, s > 0 ? `zostáva ${s < 60 ? 'chvíľa' : trvanie(Math.round(s / 60))}` : ''].filter(Boolean).join(', ')
  }
  const akcia = (u: Uloha, a: string) => urob('uloha', { id: u.id, urob: a })
  async function vsetky(v: Uloha[], a: string) { for (const u of v) await akcia(u, a) }
  const hotova = (s: StiahnutySubor): Hotova => ({
    id: String(s.id), nazov: s.nazov, pod: [s.stanica, kedy(s.od ?? s.kedy)].filter(Boolean).join(' · '), dlzka: trvanie(Math.max(1, Math.round(s.trvanie_ms / 60_000))), velkost: s.bajtov === null ? '' : gb(s.bajtov), pozor: s.poznamka,
    stav: s.bajtov === null ? 'chyba' : s.strih === 'reze' ? 'reze' : s.strih === 'hotovo' ? 'potvrdit' : s.orezany ? 'orezana' : 'nova',
  })
  const subory = $derived(app.stiahnute.map(hotova))
  const podla = (h: Hotova) => app.stiahnute.find((s) => String(s.id) === h.id)!
  const vybrana = $derived(subory.find((h) => h.id === String(orezanie.id)))
  const strih = (h: Hotova, a: string) => urob('strih', { urob: a, id: podla(h).id })
</script>

{#snippet editor()}{#if vybrana}<Orezat h={vybrana} />{/if}{/snippet}

<div class="stranka" class:posuv={app.zalozka === 'caka'} class:plna={app.zalozka === 'hotove'}>
  <div class="hlava"><h1>Sťahovanie</h1>
    <div class="segment" role="tablist" aria-label="Sťahovanie">{#each [['caka', 'Na stiahnutie', app.stahovanie?.navrh.length ?? 0], ['hotove', 'Stiahnuté', subory.length]] as const as [id, t, n] (id)}<button role="tab" aria-selected={app.zalozka === id} onclick={() => (app.zalozka = id)}>{t} <span class="cisla">{n}</span></button>{/each}</div>
    {#if rychlost}<span class="tlmene cisla">{tok(rychlost / 1e6)}</span>{/if}<span class="volno"></span>
    <button class="tl" onclick={() => urob('otvor_priecinok')}><Ikona meno="priecinok" v={18} />Otvoriť priečinok</button>
    {#if idu.length}<button class="tl" onclick={() => vsetky(idu, 'pozastavit')}><Ikona meno="pauza" v={18} />Pozastaviť všetko</button>{:else if stoja.length}<button class="tl" onclick={() => vsetky(stoja, 'pokracovat')}><Ikona meno="hrat" v={18} />Pokračovať</button>{/if}</div>
  {#if app.zalozka === 'hotove'}
    <Stiahnute polozky={subory} vybrana={vybrana?.id ?? null} orez={(h) => void orezanie.otvor(podla(h))} hraj={(h) => hra.pust({ druh: 'subor', id: podla(h).id }, { nazov: h.nazov })} ukaz={(h) => strih(h, 'ukaz')} odober={(h) => { if (h.id === vybrana?.id) orezanie.zavri(); void strih(h, 'odober') }} {editor} />
  {:else}
    {#if bezia.length}<ul class="ulohy">
      {#each bezia as u (u.id)}
        <li class:zle={u.stav === 'chyba'}>
          <div class="riadok">
            <Kvet p={u.podiel ?? 0} v={74} stoji={u.stav !== 'bezi'} />
            <div class="co"><h2 class="jeden">{u.polozka.nazov}</h2>{#if u.polozka.stanica}<p class="tlmene cisla">{riadok(u.polozka)}</p>{/if}<p class="cisla stav">{stav(u)}</p></div>
            {#if u.podiel !== null && u.stav !== 'chyba'}<b class="perc cisla">{Math.floor(u.podiel * 100)} %</b>{/if}
            {#if u.stav === 'bezi' || u.stav === 'caka'}<button class="tl tiche ikona" onclick={() => akcia(u, 'pozastavit')} title="Pozastaviť" aria-label="Pozastaviť"><Ikona meno="pauza" /></button>
            {:else}<button class="tl" onclick={() => akcia(u, 'pokracovat')}><Ikona meno="stiahnut" v={17} />{u.stav === 'chyba' ? 'Skúsiť znova' : 'Pokračovať'}</button>{/if}
            {#if u.stopy.length}<button class="tl tiche ikona" class:hore={otvorena === u.id} onclick={() => (otvorena = otvorena === u.id ? null : u.id)} aria-expanded={otvorena === u.id} aria-label="Zvuk a titulky" title="Zvuk a titulky"><Ikona meno="dole" /></button>{/if}
            <button class="tl tiche ikona" onclick={() => akcia(u, u.stav === 'chyba' ? 'odobrat' : 'zrusit')} title="Zrušiť" aria-label="Zrušiť"><Ikona meno="x" /></button>
          </div>
          {#if otvorena === u.id}<div class="stopy"><span class="tlmene">Do súboru pôjde</span>{#each u.stopy.filter((s) => s.druh !== 'obraz' && s.zapisatelna) as s (s.id)}<i>{s.meno || s.podrobnosti}</i>{:else}<span>len obraz</span>{/each}</div>{/if}
        </li>
      {/each}
    </ul>{/if}
    <div class:medzi={bezia.length}>{#if app.stav?.ucet || app.stahovanie?.navrh.length}<Front />{:else}<BezIptv />{/if}</div>
  {/if}
</div>

<style>
  .stranka { height: 100%; } .plna { display: flex; flex-direction: column; padding-bottom: 20px; } .medzi { margin-top: 34px; }
  .segment { display: flex; padding: 3px; border-radius: 12px; background: var(--plocha-2); } .segment button { height: 36px; padding: 0 17px; border-radius: 10px; font-weight: 650; font-size: 15px; color: var(--text-2); } .segment span { margin-left: 3px; opacity: 0.7; } .segment [aria-selected='true'] { background: var(--plocha); color: var(--text); box-shadow: 0 1px 4px rgb(0 0 0 / 0.14); }
  .ulohy li { padding: 16px 14px 16px 18px; border-radius: 16px; background: var(--plocha); } .ulohy li + li { margin-top: 8px; }
  .riadok { display: flex; align-items: center; gap: 18px; } .co { flex: 1; } .co h2 { font-size: 18px; } .co p { font-size: 14px; } .stav { color: var(--text-2); margin-top: 3px; user-select: text; } .zle .stav { color: var(--zle); }
  .perc { font: 820 26px var(--pismo-titul); min-width: 84px; text-align: right; } .hore :global(svg) { transform: rotate(180deg); }
  .stopy { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0 2px 92px; font-size: 14px; } .stopy i { display: inline-flex; align-items: center; height: 32px; padding: 0 13px; border-radius: 16px; font-style: normal; font-weight: 600; background: var(--akcent-jemny); color: var(--akcent-text); }
  @media (max-width: 700px) { .riadok { gap: 8px; } .riadok > :global(svg) { width: 52px; height: 52px; } .co h2 { white-space: normal; font-size: 16px; } .perc { display: none; } .stopy { margin-left: 0; } }
</style>
