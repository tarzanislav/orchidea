<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Rádio: klik na kartu hrá alebo pozastaví, hviezdička ho dá medzi obľúbené. */
  let { nazov, farba, riadok, druhy, chyba = '', hra = false, bezi = false, oblubene, klik, oblub, ponuka }: {
    nazov: string; farba: string; /** čo práve hrá, inak témy */ riadok: string; druhy: string; /** prečo vlastné rádio nehrá */ chyba?: string; hra?: boolean; bezi?: boolean; oblubene: boolean; klik: () => void; oblub: () => void; /** pravé tlačidlo a tri bodky */ ponuka?: (e: MouseEvent) => void
  } = $props()
  const skratka = $derived(nazov.replace(/^(Rádio|Radio) /, '').split(' ').map((x) => x[0]).join('').slice(0, 2).toUpperCase())
</script>

<!-- svelte-ignore a11y_no_static_element_interactions – pravé tlačidlo len opakuje tri bodky -->
<div class="r" class:hra oncontextmenu={ponuka}>
  <button class="cele" onclick={klik} aria-label={`${hra && bezi ? 'Pozastaviť' : 'Prehrať'} ${nazov}`}></button>
  <span class="logo" style:background={farba}><em>{skratka}</em><i><Ikona meno={hra && bezi ? 'pauza' : 'hrat'} v={22} /></i></span>
  <span class="t"><b class="jeden">{nazov}</b><small class="jeden">{riadok}</small><small class="jeden druhy" class:zle={!!chyba}>{chyba || druhy}</small></span>
  {#if ponuka}<button class="hv viac" data-ponuka onclick={ponuka} aria-haspopup="menu" aria-label={`Možnosti: ${nazov}`} title="Možnosti"><Ikona meno="viac" v={20} /></button>{/if}
  <button class="hv" class:je={oblubene} aria-pressed={oblubene} onclick={oblub} aria-label={`Obľúbené: ${nazov}`} title={oblubene ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={oblubene ? 'plna' : 'hviezda'} v={20} /></button>
</div>

<style>
  .r { position: relative; display: flex; align-items: center; gap: 14px; padding: 12px; border-radius: 16px; background: var(--plocha); } .r:hover { background: var(--plocha-2); } .hra { background: var(--akcent-jemny) !important; } .cele { position: absolute; inset: 0; border-radius: 16px; }
  .logo { position: relative; flex: none; display: grid; place-items: center; width: 56px; height: 56px; border-radius: 14px; color: #fff; pointer-events: none; } .logo em { font: 850 19px var(--pismo-titul); } .logo i { display: none; } .r:hover .logo i, .hra .logo i { display: grid; } .r:hover .logo em, .hra .logo em { display: none; }
  .t { flex: 1; min-width: 0; pointer-events: none; position: relative; } b, small { display: block; } b { font: 720 16px/1.3 var(--pismo-titul); } small { font-size: 14px; color: var(--text); } .druhy { margin-top: 2px; font-size: 13px; color: var(--text-2); } .hra b { color: var(--akcent-text); }
  .hv { position: relative; flex: none; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 10px; color: var(--text-3); } .hv:hover { background: var(--plocha); color: var(--text); } .hv.je { color: var(--zlata-text); }
  small.zle { color: var(--zle); font-weight: 600; }
</style>
