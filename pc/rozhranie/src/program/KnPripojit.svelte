<script lang="ts">
  import { onMount } from 'svelte'
  import Pripojit from '../komponenty/kinovna/Pripojit.svelte'
  import { kn } from './kn.svelte'
  import { oznam } from './stav.svelte'
  /* Pripojenie Kinovny kódom. Meno a heslo sa v programe nepíšu; adresu si okno nepamätá, drží ju motor. */
  const kod = $derived(kn.stav?.kod ?? null)
  const caka = $derived(!!kod || kn.pyta)
  onMount(() => { const c = setInterval(() => { if (kod) kn.tik() }, 5000); return () => clearInterval(c) })
  function kopiruj() { navigator.clipboard.writeText(kod!).then(() => oznam('Kód je skopírovaný'), () => oznam('Kód sa nepodarilo skopírovať, opíš ho ručne')) }
</script>

{#if kn.stav}<Pripojit {kod} plati={kn.plati} pripojene={kn.je} chyba={caka || kn.je ? '' : (kn.stav.sprava ?? '')} {kopiruj} hotovo={kn.hotovo} adresa={{ treba: !caka, uloz: kn.pripoj, meno: kn.stav.server, zmen: kn.zrus }} />{/if}
