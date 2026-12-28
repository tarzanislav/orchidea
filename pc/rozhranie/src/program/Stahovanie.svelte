<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kvet from '../komponenty/Kvet.svelte'
  import { tok, trvanie, velkost } from '../lib/slovnik'
  import BezIptv from './BezIptv.svelte'
  import Front from './Front.svelte'
  import type { Uloha } from './most'
  import { app, riadok, urob } from './stav.svelte'
  const ulohy = $derived(app.stahovanie?.ulohy ?? [])
  const bezia = $derived(ulohy.filter((u) => u.stav !== 'hotova'))
  const hotove = $derived(ulohy.filter((u) => u.stav === 'hotova'))
  const rychlost = $derived(ulohy.reduce((a, u) => a + (u.stav === 'bezi' ? u.bajtov_s : 0), 0))
  const gb = (b: number) => (b < 1e9 ? `${Math.round(b / 1e6)} MB` : velkost(b / 1e9))
  function stav(u: Uloha): string {
    if (u.stav === 'caka') return 'Čaká v poradí'
    if (u.stav === 'pozastavena') return `Pozastavené${u.bajtov ? `, stiahnuté ${gb(u.bajtov)}` : ''}`
    if (u.stav === 'chyba') return u.chyba ?? 'Nepodarilo sa stiahnuť'
    if (!u.bajtov) return 'Pripájam sa …'
    const s = u.podiel && u.bajtov_s ? (u.bajtov / u.podiel - u.bajtov) / u.bajtov_s : 0
    return [`Stiahnuté ${gb(u.bajtov)}`, tok(u.bajtov_s / 1e6), s > 0 ? `zostáva ${s < 60 ? 'chvíľa' : trvanie(Math.round(s / 60))}` : ''].filter(Boolean).join(' · ')
  }
  const mena = (u: Uloha, d: 'zvuk' | 'titulky') => u.stopy.filter((s) => s.druh === d && s.zapisatelna).map((s) => s.meno).join(', ')
  const akcia = (u: Uloha, a: string) => urob('uloha', { id: u.id, urob: a })
  const subor = (u: Uloha) => u.subor?.split(/[\\/]/).pop() ?? ''
</script>

<div class="stranka posuv">
  <div class="hlava"><h1>Sťahovanie</h1>{#if rychlost}<span class="tlmene cisla">{tok(rychlost / 1e6)}</span>{/if}<span class="volno"></span>
    <button class="tl" onclick={() => urob('otvor_priecinok')}><Ikona meno="priecinok" v={18} />Otvoriť priečinok</button></div>
  {#if app.stav?.ucet || app.stahovanie?.navrh.length}<Front siroky />{:else}<BezIptv />{/if}
  {#if app.stahovanie?.cakajuce.length}<p class="cakaju tlmene">Po odvysielaní pribudnú: {app.stahovanie.cakajuce.map((c) => `${c.nazov} (${c.kedy})`).join(', ')}</p>{/if}
  {#if bezia.length}
    <h2 class="medzi">Sťahuje sa</h2>
    <ul>
      {#each bezia as u (u.id)}
        <li class:zle={u.stav === 'chyba'}>
          <Kvet p={u.podiel ?? 0} v={76} stoji={u.stav !== 'bezi'} />
          <div class="co"><h3 class="jeden">{u.polozka.nazov}</h3>{#if u.polozka.stanica}<p class="cisla">{riadok(u.polozka)}</p>{/if}<p class="cisla stav">{stav(u)}</p>
            {#if u.stopy.length}<p class="stopy"><b>Zvuk</b> {mena(u, 'zvuk') || 'žiadny'}</p><p class="stopy"><b>Titulky</b> {mena(u, 'titulky') || 'žiadne'}</p>{/if}</div>
          {#if u.podiel !== null && u.stav !== 'chyba'}<b class="perc cisla">{Math.floor(u.podiel * 100)} %</b>{/if}
          {#if u.stav === 'bezi' || u.stav === 'caka'}<button class="tl tiche ikona" onclick={() => akcia(u, 'pozastavit')} title="Pozastaviť" aria-label="Pozastaviť"><Ikona meno="pauza" /></button>
          {:else}<button class="tl" onclick={() => akcia(u, 'pokracovat')}><Ikona meno="stiahnut" v={17} />{u.stav === 'chyba' ? 'Skúsiť znova' : 'Pokračovať'}</button>{/if}
          <button class="tl tiche ikona" onclick={() => akcia(u, u.stav === 'chyba' ? 'odobrat' : 'zrusit')} title="Zrušiť" aria-label="Zrušiť"><Ikona meno="x" /></button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if hotove.length}
    <h2 class="medzi">Hotové</h2>
    <ul>
      {#each hotove as u (u.id)}
        <li class="hotova"><Kvet p={1} v={46} />
          <div class="co"><h3 class="jeden">{u.polozka.nazov}</h3>{#if u.polozka.stanica}<p class="cisla">{riadok(u.polozka)}</p>{/if}<p class="jeden cisla" title={u.subor}>{subor(u)}</p><p class="stopy cisla">{[u.trvanie_s ? trvanie(Math.round(u.trvanie_s / 60)) : '', u.bajtov ? gb(u.bajtov) : '', u.zvuk?.length ? `zvuk ${u.zvuk.join(', ')}` : '', u.titulky?.length ? `titulky ${u.titulky.join(', ')}` : ''].filter(Boolean).join(' · ')}</p>{#if u.chyba}<p class="stopy">{u.chyba}</p>{/if}</div>
          <button class="tl" onclick={() => akcia(u, 'priecinok')}><Ikona meno="priecinok" v={17} />Ukázať súbor</button>
          <button class="tl tiche ikona" onclick={() => akcia(u, 'odobrat')} title="Odobrať zo zoznamu (súbor ostane)" aria-label="Odobrať zo zoznamu"><Ikona meno="x" /></button></li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .stranka { height: 100%; } .medzi { margin: 30px 0 10px; } .cakaju { margin-top: 12px; }
  ul { display: grid; gap: 8px; } li { display: flex; align-items: center; gap: 18px; padding: 14px 16px; border-radius: 16px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); }
  .co { flex: 1; } h3 { font-size: 17px; } .co p { font-size: 14px; color: var(--text-2); margin-top: 2px; user-select: text; } .stopy b { font-weight: 650; color: var(--text); } .stav { color: var(--text) !important; font-weight: 600; } .zle .stav { color: var(--zle) !important; }
  .perc { font: 820 26px var(--pismo-titul); min-width: 78px; text-align: right; }
</style>
