<script lang="ts">
  import { app, hrajRadio, prepniOblubenu } from '../lib/stav.svelte'
  import type { Radio } from '../lib/udaje'
  import RadioK from './lyra/RadioK.svelte'
  let { r }: { r: Radio } = $props()
  const hra = $derived(app.hra?.radio?.id === r.id)
</script>

<RadioK nazov={r.nazov} farba={r.farba} riadok={r.hra || r.temy.join(', ')} druhy={[r.temy.join(', '), r.znaky, r.kvalita].filter(Boolean).join(' · ')} {hra} bezi={app.hra_bezi} oblubene={app.oblubeneRadia.includes(r.id)} klik={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hrajRadio(r))} oblub={() => prepniOblubenu('oblubeneRadia', r.id)} />
