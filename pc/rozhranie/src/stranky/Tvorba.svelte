<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  const buduce: [string, string, MenoIkony][] = [['Úprava videa', 'Strih, titulky a farby', 'film'], ['Úprava fotografií', 'Vyvolanie, retuš a kreslenie', 'obraz'], ['Úprava zvuku', 'Nahrávanie, čistenie a mixovanie', 'zvuk'], ['Sadzba', 'Časopisy, knihy a plagáty', 'program']]
</script>

<div class="stranka">
  <div class="hlava"><h1>Tvorba</h1></div>
  <p>Tieto moduly ešte neexistujú. Stránka len ukazuje, kam by pribudli, aby sa horný rad nemusel meniť.</p>
  <ul>{#each buduce as [n, o, i] (n)}<li><Ikona meno={i} v={34} /><b>{n}</b><small>{o}</small></li>{/each}</ul>
</div>

<style>
  p { color: var(--text-2); max-width: 62ch; }
  ul { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 14px; margin-top: 24px; }
  li { padding: 26px 24px; border-radius: var(--r-velky); background: var(--plocha); } li :global(svg) { color: var(--akcent-text); margin-bottom: 20px; }
  b { display: block; font: 780 20px/1.2 var(--pismo-titul); } small { display: block; margin-top: 4px; font-size: 14px; color: var(--text-2); }
</style>
