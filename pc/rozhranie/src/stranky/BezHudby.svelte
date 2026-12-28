<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { app, chod, oznam } from '../lib/stav.svelte'
</script>

<div class="stranka"><Prazdne ikona="hudba" kresba="hudba-a-divadlo" nadpis="Kde máš hudbu?" text="Vyber priečinok v počítači. Súbory ostanú na mieste, ORCHIDEA si len prečíta názvy, interpretov a obaly. Rádiá hrajú aj bez toho."><button class="tl hlavne velke" onclick={() => { app.ucty.hudba = true; oznam('Tu sa otvorí výber priečinka') }}><Ikona meno="priecinok" />Vybrať priečinok</button>{#if app.ano.radia}<button class="tl velke" onclick={() => chod('radia')}><Ikona meno="radio" />Rádiá</button>{/if}</Prazdne></div>
