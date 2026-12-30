<script lang="ts">
  import Pripojit from '../komponenty/kinovna/Pripojit.svelte'
  import { app, chod, oznam } from '../lib/stav.svelte'
  /** Pripojenie Kinovny s vymysleným kódom. */
  const KOD = 'KVET-4827'
  let pripojene = $state(false)
  function kopiruj() { navigator.clipboard?.writeText(KOD).then(() => oznam('Kód je skopírovaný'), () => oznam('Kód sa nepodarilo skopírovať, opíš ho ručne')) }
  function hotovo() { app.ucty.kinovna = true; chod('prehlad') }
</script>

<Pripojit kod={KOD} plati={9} {pripojene} {kopiruj} {hotovo} prihlas={hotovo} prehliadac={() => { oznam('Tu sa otvorí stránka Kinovny v prehliadači'); setTimeout(() => (pripojene = true), 1800) }} adresa={{ treba: false, uloz: () => oznam('Adresa servera je uložená') }} />
