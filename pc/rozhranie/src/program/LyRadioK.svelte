<script lang="ts">
  import NazovZoznamu from '../komponenty/lyra/NazovZoznamu.svelte'
  import RadioK from '../komponenty/lyra/RadioK.svelte'
  import { hra } from './hra.svelte'
  import { hrajRadio, jeHrana, ly, oblubene, prepniOblubene } from './ly.svelte'
  import { ponukaRadia } from './lyUkony.svelte'
  import { prikaz, type LyRadio } from './most'
  import { obnov, oznam } from './stav.svelte'
  let { r }: { r: LyRadio } = $props()
  let menuje = $state(false)
  const je = $derived(jeHrana(r.kluc)), znaky = $derived(r.stav === 'overuje' ? 'overujem adresu …' : r.vlastne ? 'pridané tebou' : r.bez_reklam ? 'bez reklám' : r.posluchaci ? 'platia poslucháči' : r.verejnopravne ? 'verejnoprávne' : '')
  async function premenuj(nazov: string) {
    menuje = false
    if (!nazov || nazov === r.nazov) return
    try { await prikaz('ly_radio_uprav', { urob: 'premenuj', kluc: r.kluc, nazov }); ly.zmena++; await obnov() } catch (e) { oznam((e as Error).message) }
  }
</script>

{#if menuje}<div class="meno"><NazovZoznamu id="radio-premenovat" text={r.nazov} tlacidlo="Premenovať" hotovo={premenuj} zavri={() => (menuje = false)} /></div>
{:else}<RadioK nazov={r.nazov} farba={r.farba} riadok={(je && ly.hra?.radio?.hra) || r.hra || r.temy.join(', ')} druhy={[r.temy.join(', '), znaky, r.kvalita].filter(Boolean).join(' · ')} chyba={r.stav === 'chyba' ? (r.chyba ?? 'Rádio nehrá') : ''} hra={je} bezi={hra.bezi} oblubene={oblubene(r.kluc, r.oblubene)} klik={() => hrajRadio(r)} oblub={() => prepniOblubene(r.kluc, r.oblubene)} ponuka={r.vlastne ? (e) => ponukaRadia(e, r, () => (menuje = true)) : undefined} />{/if}

<style>.meno { display: flex; align-items: center; min-height: 80px; padding: 12px; border-radius: 16px; background: var(--plocha); } .meno :global(form) { flex-wrap: wrap; }</style>
