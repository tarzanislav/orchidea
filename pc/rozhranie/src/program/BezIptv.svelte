<script lang="ts">
  /* Program funguje aj bez IPTV: TV program je z verejných stránok staníc, sťahovať sa dá až s účtom. */
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import { app } from './stav.svelte'
</script>

<div class="bez">
  <Kresba meno="modul-televizia" v={150} />
  <h2>Máš IPTV?</h2>
  <p>Pridaj ju a v programe budú tvoje stanice. Relácie, ktoré sa už vysielali, si potom stiahneš.</p>
  <button class="tl hlavne velke" onclick={() => (app.prihlasenie = true)}><Ikona meno="osoba" v={19} />Pridať IPTV</button>
  <p class="male tlmene">TV program je zatiaľ z verejných stránok staníc.</p>
</div>

<style>
  .bez { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; min-height: 0; padding: 24px 26px; text-align: center; }
  p { max-width: 380px; color: var(--text-2); } .male { margin-top: 10px; }
</style>
