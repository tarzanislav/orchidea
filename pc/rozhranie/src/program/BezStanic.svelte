<script lang="ts">
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import { S } from '../lib/slovnik'
  import { MOJ, VSETKY, vyber } from './stanice.svelte'
  import { app, chod } from './stav.svelte'
  /** Prečo TV program alebo Živá TV nemá čo ukázať a čo s tým. */
</script>

{#if !app.stanice.length}
  {#if vyber.bez && app.stav?.stranky_nejdu}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Program staníc sa nepodarilo načítať" text="Skontroluj internet, o chvíľu to skúsim znova." />
  {:else if app.stav?.bez_spojenia}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Server neodpovedá" text="Skontroluj internet, skúšam sa pripojiť znova." />
  {:else if app.stav?.stanice && !vyber.bez}<PrazdneMiesto ikona="program" kresba="prazdny-stol" nadpis="V účte nie sú žiadne stanice" />
  {:else}<PrazdneMiesto ikona="program" kresba="nacitavam-program" nadpis={vyber.bez ? 'Načítavam program staníc …' : 'Načítavam stanice …'} caka />{/if}
{:else if vyber.hladat}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis="Takú stanicu tu nemáš" text="Skús kratší názov."><button class="tl" onclick={() => (vyber.hladat = '')}>{S.vsetko}</button></PrazdneMiesto>
{:else if vyber.skupina === MOJ}<PrazdneMiesto ikona="program" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Vyber si stanice, ktoré naozaj sleduješ, a zoraď ich podľa seba."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => vyber.vyber(VSETKY)}>{S.vsetko}</button></PrazdneMiesto>
{:else}<PrazdneMiesto ikona="program" kresba="nic-sa-nenaslo" nadpis="V tejto skupine nie je žiadna stanica"><button class="tl" onclick={() => vyber.vyber(VSETKY)}>{S.vsetko}</button></PrazdneMiesto>{/if}
