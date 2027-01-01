<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import MojeZoznamy from '../komponenty/kinovna/MojeZoznamy.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { S } from '../lib/slovnik'
  import { app, oznam } from '../lib/stav.svelte'
  import { prepniZoznam, zapnuty, zmazZoznam, zrusZoznam } from '../lib/ponuka.svelte'
  import { obdobieText } from '../lib/tematicke'
  import { poctom as pocet, titul } from '../lib/udaje'
  import UrobitTematicky from './UrobitTematicky.svelte'
  const otvoreny = $derived(app.zoznamy.find((z) => z.nazov === app.zoznam))
  function vytvor(n: string) { if (!app.zoznamy.some((z) => z.nazov === n)) { app.zoznamy.push({ nazov: n, tituly: [] }); oznam(`Zoznam ${n} je vytvorený`) } }
  /** Tematický zoznam, ktorý z tohto zoznamu vznikol. */
  const tem = (n: string) => app.tematicke.find((t) => t.z === n)
  const jeho = $derived(otvoreny && tem(otvoreny.nazov))
  const zmeneny = $derived(jeho?.uverejnene && otvoreny && jeho.uverejnene.join() !== otvoreny.tituly.join())
  const popisTem = (t: NonNullable<typeof jeho>) => `${t.pre === 'vsetci' ? 'Tematický zoznam pre všetkých' : 'Tematický zoznam, len pre mňa'}, ${obdobieText(t.kedy)}`
  function uverejniZmeny() { const id = jeho!.id; app.tematicke = app.tematicke.map((t) => (t.id === id ? { ...t, uverejnene: [...otvoreny!.tituly] } : t)); oznam('Zmeny sú uverejnené') }
</script>

<div class="stranka">
  {#if otvoreny && app.robim}{#key otvoreny.nazov}<UrobitTematicky z={otvoreny} je={jeho} zavri={() => (app.robim = '')} />{/key}
  {:else if otvoreny}
    <button class="tl spat" onclick={() => (app.zoznam = null)}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    <div class="hlava"><h1>{otvoreny.nazov}</h1><span class="tlmene cisla">{otvoreny.tituly.length}</span><span class="volno"></span><button class="tl tiche" onclick={() => zmazZoznam(otvoreny.nazov)}>Zmazať zoznam</button>{#if !jeho}<button class="tl" disabled={!otvoreny.tituly.length} title={otvoreny.tituly.length ? undefined : 'Najprv doň pridaj aspoň jeden titul'} onclick={() => (app.robim = 'udaje')}><Ikona meno="iskra" v={18} />Urobiť tematický zoznam</button>{/if}</div>
    {#if jeho}<div class="jetem"><Ikona meno={jeho.pre === 'vsetci' ? 'svet' : 'iskra'} v={22} /><span><b>{jeho.nazov}</b><small>{popisTem(jeho)}{zapnuty(jeho) ? '' : ', tebe sa neukazuje'}{zmeneny ? '. Odvtedy sa zmenil, ostatní vidia ešte starý.' : ''}</small></span>{#if zmeneny}<button class="tl hlavne" onclick={uverejniZmeny}>Uverejniť zmeny</button>{/if}<button class="tl" onclick={() => (app.robim = 'udaje')}>Upraviť</button><button class="tl tiche" onclick={() => prepniZoznam(jeho)}>{zapnuty(jeho) ? 'Vypnúť' : 'Zapnúť'}</button><button class="tl tiche" onclick={() => zrusZoznam(jeho)}>Zrušiť zoznam</button></div>{/if}
    {#if otvoreny.tituly.length}<div class="mriezka">{#each otvoreny.tituly as id (id)}<Plagat t={titul(id)} />{/each}</div>
    {:else}<Prazdne ikona="zoznam" kresba="prazdny-stol" nadpis="Zoznam je zatiaľ prázdny" text="Pri filme alebo seriáli zvoľ Pridať do zoznamu." />{/if}
  {:else}
    <MojeZoznamy zoznamy={app.zoznamy.map((z) => ({ id: z.nazov, nazov: z.nazov, pod: `${pocet(z.tituly.length)}${tem(z.nazov) ? ', tematický' : ''}`, obrazkov: z.tituly.length }))} otvor={(id) => (app.zoznam = id)} {vytvor}>
      {#snippet obraz(id, i)}{@const t = titul(app.zoznamy.find((z) => z.nazov === id)!.tituly[i]!)}<Obraz scena={t.scena} paleta={t.paleta} />{/snippet}</MojeZoznamy>
  {/if}
</div>

<style>
  .spat { margin-bottom: 16px; } .jetem { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 14px; margin-bottom: 22px; padding: 12px 14px 12px 18px; border-radius: 16px; background: var(--plocha); } .jetem > span { flex: 1; min-width: 220px; } .jetem small { color: var(--text-2); }
  b, small { display: block; } b { font: 750 17px/1.3 var(--pismo-titul); } small { font-size: 13.5px; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; }
</style>
