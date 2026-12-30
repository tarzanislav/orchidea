<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import type { Hotova } from './stiahnute'
  /** Stiahnuté súbory v malých riadkoch; vedľa nich sa otvorí orezanie. */
  let { polozky, vybrana, orez, hraj, ukaz, odober, editor }: {
    polozky: Hotova[]; vybrana: string | null; orez: (h: Hotova) => void; /** bez prehrávača sa tlačidlo neukáže */ hraj?: (h: Hotova) => void; ukaz: (h: Hotova) => void; odober: (h: Hotova) => void; editor?: Snippet
  } = $props()
</script>

<div class="dve" class:sEditorom={vybrana}>
  <ul class="posuv">
    {#each polozky as h (h.id)}
      <li class:je={vybrana === h.id} class:bezHrania={!hraj}>
        {#if hraj}<button class="tl tiche ikona" onclick={() => hraj(h)} disabled={h.stav === 'chyba'} aria-label={`Prehrať ${h.nazov}`} title="Prehrať"><Ikona meno="hrat" v={18} /></button>{/if}
        <span class="co"><b class="jeden" title={h.nazov}>{h.nazov}</b><small class="jeden" class:pozor={h.pozor} title={h.pozor}>{h.stav === 'chyba' ? 'Súbor už nie je v priečinku' : h.pozor ?? h.pod}</small></span>
        {#if h.stav === 'orezana'}<em><Ikona meno="fajka" v={15} />Orezané</em>{:else if h.stav === 'reze'}<em class="bezi">Orezáva sa …</em>{/if}
        <span class="miery cisla">{h.dlzka}</span><span class="miery cisla">{h.velkost}</span>
        <button class="tl orez" onclick={() => orez(h)} disabled={h.stav === 'chyba'} aria-pressed={vybrana === h.id} class:caka={h.stav === 'potvrdit'}>{h.stav === 'potvrdit' ? 'Skontrolovať' : 'Orezať'}</button>
        <button class="tl tiche ikona skor" onclick={() => ukaz(h)} aria-label={`Ukázať súbor ${h.nazov}`} title="Ukázať súbor"><Ikona meno="priecinok" v={18} /></button>
        <button class="tl tiche ikona skor" onclick={() => odober(h)} aria-label={`Odobrať ${h.nazov} zo zoznamu`} title="Odobrať zo zoznamu, súbor ostane"><Ikona meno="x" v={18} /></button>
      </li>
    {:else}<li class="nic">Zatiaľ tu nič nie je. Čo stiahneš, nájdeš tu a môžeš to orezať.</li>{/each}
  </ul>
  {@render editor?.()}
</div>

<style>
  .dve { flex: 1; display: grid; min-height: 0; gap: 16px; } .sEditorom { grid-template-columns: minmax(330px, 4fr) minmax(0, 7fr); }
  ul { align-self: start; max-height: 100%; border-radius: 14px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); }
  li { display: flex; align-items: center; gap: 10px; height: 50px; padding: 0 8px 0 6px; } li + li { border-top: 1px solid var(--ciara); } li:hover { background: var(--plocha-2); } li.je { background: var(--akcent-jemny); }
  .co { flex: 1; min-width: 0; } b { display: block; font-weight: 650; font-size: 15px; } small { display: block; font-size: 13px; color: var(--text-2); } .miery { flex: none; width: 86px; text-align: right; font-size: 14px; color: var(--text-2); }
  em { display: inline-flex; align-items: center; gap: 4px; font-style: normal; font-weight: 650; font-size: 13px; color: var(--dobre); } .orez { height: 32px; padding: 0 13px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--ciara-2); } .tl:disabled { opacity: 0.4; cursor: default; }
  .bezHrania { padding-left: 16px; } .nic { padding: 0 16px; color: var(--text-2); } .nic:hover { background: none; } small.pozor { color: var(--zle); } .bezi { color: var(--text-2); } .orez.caka { background: var(--akcent); color: var(--na-akcente) !important; box-shadow: none; }
  .sEditorom .miery, .sEditorom .skor, .sEditorom em { display: none; }
  @media (max-width: 1000px) { .sEditorom { grid-template-columns: minmax(0, 1fr); } .sEditorom ul { display: none; } }
</style>
