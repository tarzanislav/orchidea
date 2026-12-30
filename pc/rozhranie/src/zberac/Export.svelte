<script lang="ts">
  import { hlaska, urob } from './stav.svelte'
  let { zavri }: { zavri: () => void } = $props()
  const FORMATY = [['xlsx', 'Excel (.xlsx)', 'tabuľky a grafy na ďalšie počítanie'], ['docx', 'Word (.docx)', 'správa na čítanie a tlač'], ['pdf', 'PDF', 'hotový dokument, nedá sa upraviť'], ['html', 'Webová stránka (.html)', 'otvorí sa v prehliadači'], ['csv', 'CSV', 'len čísla, pre iné programy']] as const
  let format = $state<string>('xlsx'), okienko: HTMLElement | undefined = $state()
  $effect(() => okienko?.querySelector('input')?.focus())
  async function uloz() { zavri(); hlaska('Vyber miesto. Príprava súboru potom chvíľu trvá.'); await urob('export', { format }) }
  /** Tabulátor ostáva v okienku. */
  function klaves(e: KeyboardEvent) {
    if (e.key !== 'Tab' || !okienko) return
    const f = [...okienko.querySelectorAll<HTMLElement>('input:checked, button')], a = document.activeElement
    if (e.shiftKey && a === f[0]) { f.at(-1)!.focus(); e.preventDefault() } else if (!e.shiftKey && a === f.at(-1)) { f[0].focus(); e.preventDefault() }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events – klik vedľa; klávesom ho zavrie Esc -->
<div class="zaves" onclick={(e) => { if (e.target === e.currentTarget) zavri() }} onkeydown={klaves}>
  <div class="okienko" role="dialog" aria-modal="true" aria-labelledby="ex" bind:this={okienko}><h2 id="ex">Exportovať</h2>
    <p style="color:var(--text-2)">Do jedného súboru: výsledky meraní všetkých krabičiek, údaje grafov, aktualizácie a zapísané karty.</p>
    <fieldset class="volby" style="border:0;padding:0;margin:0"><legend class="skryte">Formát súboru</legend>
      {#each FORMATY as [id, nazov, popis] (id)}<label><input type="radio" name="format" value={id} bind:group={format} /><span>{nazov}<small>{popis}</small></span></label>{/each}</fieldset>
    <div class="riadok" style="justify-content:flex-end"><button class="tl tiche" onclick={zavri}>Zrušiť</button><button class="tl hlavne" onclick={uloz}>Vybrať miesto a uložiť…</button></div></div>
</div>
