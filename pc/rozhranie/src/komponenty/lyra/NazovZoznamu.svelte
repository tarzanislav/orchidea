<script lang="ts">
  /** Jedno pole na názov nového alebo premenovaného zoznamu skladieb. */
  let { id, text = '', popis = '', tlacidlo, hotovo, zavri }: { id: string; text?: string; popis?: string; tlacidlo: string; hotovo: (nazov: string) => void; /** tlačidlo Zavrieť */ zavri?: () => void } = $props()
  // svelte-ignore state_referenced_locally – začína sa tým, čo zoznam má
  let h = $state(text)
  const zameraj = (n: HTMLInputElement) => { n.focus(); n.select() }
</script>

<form onsubmit={(e) => { e.preventDefault(); hotovo(h.trim()) }}><label class="pole"><input {id} use:zameraj bind:value={h} placeholder={popis || undefined} aria-label="Názov zoznamu" /></label><button class="tl hlavne">{tlacidlo}</button>{#if zavri}<button type="button" class="tl tiche" onclick={zavri}>Zavrieť</button>{/if}</form>

<style>form { display: flex; gap: 8px; }</style>
