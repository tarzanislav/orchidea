<script lang="ts">
  import Ikona from './Ikona.svelte'
  import Karty from './Karty.svelte'
  import Okna from './Okna.svelte'
  import Otvorit from './otvorit/Otvorit.svelte'
  import type { OtvoritAkcie } from './otvorit/otvorit'
  import { chytOkno, type Karta, type Okno } from './kostra'
  /** Horný okraj okna: v programe sa zaň okno chytí a presúva, dvojklik ho zväčší. */
  let { karty, uzke = false, hladaj, otvorit, stahovanie, nastavenia, noc, prepniRezim, okno }: {
    karty: Karta[]; uzke?: boolean; hladaj?: () => void; /** vlastné video: súbor, priečinok, adresa */ otvorit?: OtvoritAkcie
    stahovanie?: { pocet: number; je: boolean; otvor: () => void }; nastavenia?: { je: boolean; otvor: () => void }
    noc: boolean; prepniRezim: () => void; okno?: Okno;
  } = $props()
</script>

<!-- svelte-ignore a11y_no_static_element_interactions – presúvanie okna; to isté robia klávesy Windows a šípky -->
<header class:karty={!uzke} onmousedown={(e) => chytOkno(okno, e)}>
  <div class="znacka"><img src="./orchidea.png" alt="" width="28" height="28" draggable="false" /><b>ORCHIDEA</b></div>
  {#if !uzke}<Karty druh="navrchu" {karty} />{/if}
  {#if hladaj}<button class="hladat" onclick={hladaj} title="Hľadať vo všetkom (Ctrl K)">
    <Ikona meno="hladat" v={18} /><span class="jeden">{uzke ? 'Hľadať film, stanicu alebo skladbu' : 'Hľadať vo všetkom'}</span><kbd>Ctrl K</kbd>
  </button>{:else}<span></span>{/if}
  <div class="vpravo">
    {#if otvorit}<Otvorit akcie={otvorit} ikona />{/if}
    {#if stahovanie && !uzke}<button class="tl tiche ikona" aria-current={stahovanie.je ? 'page' : undefined} onclick={stahovanie.otvor} title="Sťahovanie" aria-label={`Sťahovanie, v poradí ${stahovanie.pocet}`}><Ikona meno="stiahnut" v={20} />{#if stahovanie.pocet}<em class="cisla">{stahovanie.pocet}</em>{/if}</button>{/if}
    {#if nastavenia}<button class="tl tiche ikona" aria-current={nastavenia.je ? 'page' : undefined} onclick={nastavenia.otvor} title="Nastavenia" aria-label="Nastavenia"><Ikona meno="nastavenia" v={20} /></button>{/if}
    <button class="tl tiche ikona" onclick={prepniRezim} title={noc ? 'Denný vzhľad' : 'Nočný vzhľad'} aria-label={noc ? 'Denný vzhľad' : 'Nočný vzhľad'}><Ikona meno={noc ? 'slnko' : 'mesiac'} v={18} /></button>
    <Okna {okno} />
  </div>
</header>

<style>
  header { grid-area: vrch; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 520px) minmax(0, 1fr); align-items: center; gap: 14px; padding: 0 0 0 16px; background: var(--panel); }
  header.karty { grid-template-columns: auto auto minmax(38px, 1fr) auto; gap: 18px; }
  .znacka { display: flex; align-items: center; gap: 11px; }
  .znacka img { border-radius: 8px; }
  .znacka b { font: 850 16px var(--pismo-titul); letter-spacing: 0.045em; }
  .hladat { display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 8px 0 13px; border-radius: 10px; background: var(--plocha); color: var(--text-3); font-size: 14px; transition: background-color 0.15s; }
  .karty .hladat { justify-self: end; width: min(300px, 100%); }
  .hladat:hover { background: var(--plocha-2); color: var(--text-2); }
  .hladat span { flex: 1; }
  kbd { font: 600 13px var(--pismo); padding: 2px 8px; border-radius: 6px; background: var(--panel); color: var(--text-3); white-space: nowrap; }
  .vpravo { display: flex; justify-content: flex-end; align-items: center; height: 100%; }
  .vpravo :global(.koren) { height: 38px; } .vpravo .tl { position: relative; } .vpravo [aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  em { position: absolute; top: 0; right: 0; min-width: 18px; padding: 0 5px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/18px var(--pismo); text-align: center; }
  @media (max-width: 1240px) { .karty .znacka b { display: none; } header.karty { gap: 12px; } }
  @media (max-width: 1080px) { .karty .hladat { width: 38px; padding: 0; justify-content: center; } .karty .hladat span, .karty kbd { display: none; } }
  @media (max-width: 760px) {
    header { grid-template-columns: auto minmax(0, 1fr) auto; padding-left: 12px; }
    .znacka b, kbd { display: none; }
  }
</style>
