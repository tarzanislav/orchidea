<script lang="ts">
  import Zostavit from '../komponenty/program/Zostavit.svelte'
  import { app, chod, cisty, oznam, staniceSkupiny } from '../lib/stav.svelte'
  import { skupiny } from '../lib/udaje'
  import { stanicaTv } from '../navrh/program.svelte'
</script>

<Zostavit stanice={(g, q) => staniceSkupiny(g ?? 'Všetky').filter((s) => cisty(s.nazov).includes(cisty(q))).map(stanicaTv)} moje={app.mojProgram} zmen={(z) => (app.mojProgram = z)} skupiny={skupiny.filter((s) => s !== 'Môj program').map((s) => ({ id: s, text: s }))}
  hotovo={() => { app.skupinaProgramu = 'Môj program'; chod('program') }} {oznam} dovetok="Mení ich aj hviezdička v Živej TV." pohyb={app.ano.pohyb} kresby={app.ano.kresby} />
