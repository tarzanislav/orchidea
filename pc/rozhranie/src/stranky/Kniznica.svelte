<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import { S } from '../lib/slovnik'
  import { app, otvor, type Stranka } from '../lib/stav.svelte'
  import { tituly, vZdroji, type Titul } from '../lib/udaje'
  let { co }: { co: Stranka } = $props()
  // svelte-ignore state_referenced_locally – stránka sa pri zmene výberu vytvorí nanovo
  const [nadpis, patri] = ({
    vod: ['Filmy z IPTV', (t) => vZdroji(t, 'IPTV')],
    filmy: ['Filmy', (t) => t.druh === 'film' && vZdroji(t, 'Kinovna')],
    serialy: ['Seriály', (t) => t.druh === 'serial' && vZdroji(t, 'Kinovna')],
    rozpozerane: ['Rozpozerané', (t) => !!t.priebeh && vZdroji(t, 'Kinovna')],
    chcem: ['Chcem vidieť', (t) => app.chcem.includes(t.id)],
    rozpravky: ['Rozprávky', (t) => t.zoznam === 'rozpravky'],
    fond: ['Zlatý fond', (t) => t.zoznam === 'fond'],
  } as Partial<Record<Stranka, [string, (t: Titul) => boolean]>>)[co]!
  let filter = $state('Všetko')
  let radenie = $state('nove')
  let kvalita = $state(false)
  const moje = $derived(tituly.filter(patri))
  const zanre = $derived(['Všetko', ...new Set(moje.flatMap((t) => t.zaner))])
  const zoznam = $derived(moje
    .filter((t) => (filter === 'Všetko' || t.zaner.includes(filter)) && (!kvalita || t.kvalita.startsWith('4K')))
    .sort((a, b) => (radenie === 'nazov' ? a.nazov.localeCompare(b.nazov, 'sk') : radenie === 'hodnotenie' ? b.hodnotenie - a.hodnotenie : b.rok - a.rok)))
</script>

<div class="stranka">
  <div class="hlava">
    <h1>{nadpis}</h1><span class="tlmene cisla">{zoznam.length}</span><span class="volno"></span>
    {#if moje.length > 2}<button class="tl" onclick={() => otvor(moje[Math.floor(Math.random() * moje.length)]!)}>{S.nahodne}</button>{/if}
    <label class="vyber"><span class="skryte">Zoradiť</span><select id="radenie" bind:value={radenie}><option value="nove">Od najnovších</option><option value="nazov">Podľa názvu</option><option value="hodnotenie">Podľa hodnotenia</option></select><Ikona meno="dole" v={15} /></label>
  </div>
  <div class="pilulky">
    {#each zanre as z (z)}<button class="pilulka" aria-pressed={filter === z} onclick={() => (filter = z)}>{z}</button>{/each}
    <button class="pilulka" aria-pressed={kvalita} onclick={() => (kvalita = !kvalita)}>Len 4K</button>
  </div>
  <div class="mriezka">{#each zoznam as t (t.id)}<Plagat {t} />{/each}</div>
  {#if !zoznam.length}<div class="nic"><h2>Tu zatiaľ nič nie je</h2><p>{co === 'chcem' && !moje.length ? 'Pri filme alebo seriáli klikni na záložku a nájdeš ho tu.' : 'Skús iný žáner alebo vypni výber 4K.'}</p><button class="tl" onclick={() => { filter = 'Všetko'; kvalita = false }}>{S.vsetko}</button></div>{/if}
</div>

<style>
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; margin-top: 24px; }
  .vyber { position: relative; display: flex; align-items: center; }
  .vyber :global(svg) { position: absolute; right: 13px; pointer-events: none; }
  .nic { display: grid; justify-items: center; gap: 10px; padding: 50px 0; text-align: center; color: var(--text-2); }
  @media (max-width: 640px) { .mriezka { grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 18px 12px; } }
</style>
