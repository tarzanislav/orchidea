<script lang="ts">
  /** Vlastné rádio: názov a adresa prúdu. */
  let { pridaj, zavri }: { /** `false` = nepodarilo sa, formulár ostane */ pridaj: (nazov: string, adresa: string) => boolean | Promise<boolean>; zavri: () => void } = $props()
  let nazov = $state(''), adresa = $state(''), posiela = $state(false)
  const chyba = $derived(!adresa.trim() ? '' : /^https?:\/\/\S+\.\S+/.test(adresa.trim()) ? '' : 'Adresa má začínať https:// alebo http://')
  const zameraj = (n: HTMLInputElement) => n.focus()
  async function posli(e: Event) {
    e.preventDefault()
    if (!nazov.trim() || !adresa.trim() || chyba || posiela) return
    posiela = true
    if (await pridaj(nazov.trim(), adresa.trim())) zavri()
    posiela = false
  }
</script>

<form onsubmit={posli}><label><span>Názov</span><span class="pole"><input id="radio-nazov" use:zameraj bind:value={nazov} placeholder="Moje rádio" /></span></label><label class="sir"><span>Adresa prúdu</span><span class="pole"><input id="radio-adresa" bind:value={adresa} placeholder="https://…" aria-describedby="radio-chyba" /></span></label><button class="tl hlavne" disabled={!nazov.trim() || !adresa.trim() || !!chyba || posiela}>Pridať</button><button type="button" class="tl tiche" onclick={zavri}>Zavrieť</button><p id="radio-chyba">{chyba || 'Adresu nájdeš na stránke rádia, zvyčajne pri odkaze pre prehrávače.'}</p></form>

<style>
  form { display: flex; flex-wrap: wrap; align-items: end; gap: 10px 12px; margin-bottom: 18px; padding: 16px 18px; border-radius: 16px; background: var(--plocha); } form label { display: grid; gap: 6px; font-weight: 600; font-size: 14px; } .sir { flex: 1; min-width: 240px; } .sir .pole { width: 100%; } .pole { background: var(--plocha-2); } form p { flex-basis: 100%; font-size: 13.5px; color: var(--text-2); }
</style>
