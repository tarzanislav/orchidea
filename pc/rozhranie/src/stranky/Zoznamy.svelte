<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { S } from '../lib/slovnik'
  import { app, oznam } from '../lib/stav.svelte'
  import { obdobieText } from '../lib/tematicke'
  import { poctom as pocet, titul } from '../lib/udaje'
  import UrobitTematicky from './UrobitTematicky.svelte'
  let nove = $state<string | null>(null)
  const otvoreny = $derived(app.zoznamy.find((z) => z.nazov === app.zoznam))
  const zameraj = (n: HTMLInputElement) => n.focus()
  function vytvor() {
    const n = nove?.trim()
    if (n && !app.zoznamy.some((z) => z.nazov === n)) { app.zoznamy.push({ nazov: n, tituly: [] }); oznam(`Zoznam ${n} je vytvorený`) }
    nove = null
  }
  /** Tematický zoznam, ktorý z tohto zoznamu vznikol. */
  const tem = (n: string) => app.tematicke.find((t) => t.z === n)
  const jeho = $derived(otvoreny && tem(otvoreny.nazov))
  const zmeneny = $derived(jeho?.uverejnene && otvoreny && jeho.uverejnene.join() !== otvoreny.tituly.join())
  const popisTem = (t: NonNullable<typeof jeho>) => `${t.pre === 'vsetci' ? 'Tematický zoznam pre všetkých' : 'Tematický zoznam, len pre mňa'}, ${obdobieText(t.kedy)}`
  function zrusTem() { oznam(`${jeho!.nazov}: ${jeho!.pre === 'vsetci' ? 'prestane sa ukazovať všetkým' : 'už nie je tematický zoznam'}`); app.tematicke = app.tematicke.filter((t) => t !== jeho) }
  function uverejniZmeny() { const id = jeho!.id; app.tematicke = app.tematicke.map((t) => (t.id === id ? { ...t, uverejnene: [...otvoreny!.tituly] } : t)); oznam('Zmeny sú uverejnené') }
</script>

<div class="stranka">
  {#if otvoreny && app.robim}{#key otvoreny.nazov}<UrobitTematicky z={otvoreny} je={jeho} zavri={() => (app.robim = '')} />{/key}
  {:else if otvoreny}
    <button class="tl spat" onclick={() => (app.zoznam = null)}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    <div class="hlava"><h1>{otvoreny.nazov}</h1><span class="tlmene cisla">{otvoreny.tituly.length}</span><span class="volno"></span><button class="tl tiche" onclick={() => { app.tematicke = app.tematicke.filter((t) => t !== jeho); app.zoznamy = app.zoznamy.filter((z) => z !== otvoreny); app.zoznam = null }}>Zmazať zoznam</button>{#if !jeho}<button class="tl" disabled={!otvoreny.tituly.length} title={otvoreny.tituly.length ? undefined : 'Najprv doň pridaj aspoň jeden titul'} onclick={() => (app.robim = 'udaje')}><Ikona meno="iskra" v={18} />Urobiť tematický zoznam</button>{/if}</div>
    {#if jeho}<div class="jetem"><Ikona meno={jeho.pre === 'vsetci' ? 'svet' : 'iskra'} v={22} /><span><b>{jeho.nazov}</b><small>{popisTem(jeho)}{zmeneny ? '. Odvtedy sa zmenil, ostatní vidia ešte starý.' : ''}</small></span>{#if zmeneny}<button class="tl hlavne" onclick={uverejniZmeny}>Uverejniť zmeny</button>{/if}<button class="tl" onclick={() => (app.robim = 'udaje')}>Upraviť</button><button class="tl tiche" onclick={zrusTem}>{jeho.pre === 'vsetci' ? 'Prestať uverejňovať' : 'Zrušiť tematický'}</button></div>{/if}
    {#if otvoreny.tituly.length}<div class="mriezka">{#each otvoreny.tituly as id (id)}<Plagat t={titul(id)} />{/each}</div>
    {:else}<Prazdne ikona="zoznam" kresba="prazdny-stol" nadpis="Zoznam je zatiaľ prázdny" text="Pri filme alebo seriáli zvoľ Pridať do zoznamu." />{/if}
  {:else}
    <div class="hlava"><h1>Moje zoznamy</h1><span class="volno"></span>
      {#if nove === null}<button class="tl hlavne" onclick={() => (nove = '')}><Ikona meno="plus" v={18} />Nový zoznam</button>
      {:else}<form onsubmit={(e) => { e.preventDefault(); vytvor() }}><label class="pole"><input id="novy-zoznam" use:zameraj bind:value={nove} placeholder="Názov zoznamu" aria-label="Názov zoznamu" /></label><button class="tl hlavne">Vytvoriť</button><button type="button" class="tl tiche" onclick={() => (nove = null)}>Zrušiť</button></form>{/if}</div>
    <div class="zoznamy">
      {#each app.zoznamy as z (z.nazov)}
        <button onclick={() => (app.zoznam = z.nazov)}><span class="kopa">{#each z.tituly.slice(0, 3) as id, i (id)}{@const t = titul(id)}<span style:--i={i}><Obraz scena={t.scena} paleta={t.paleta} /></span>{:else}<em><Ikona meno="zoznam" v={30} /></em>{/each}</span><b class="jeden">{z.nazov}</b><small>{pocet(z.tituly.length)}{tem(z.nazov) ? ', tematický' : ''}</small></button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .spat { margin-bottom: 16px; } .jetem { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 14px; margin-bottom: 22px; padding: 12px 14px 12px 18px; border-radius: 16px; background: var(--plocha); } .jetem > span { flex: 1; min-width: 220px; } .jetem small { color: var(--text-2); } form { display: flex; gap: 8px; flex-wrap: wrap; }
  .zoznamy { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 22px 18px; } .zoznamy button { padding: 12px 12px 14px; border-radius: 18px; } .zoznamy button:hover { background: var(--plocha); }
  .kopa { position: relative; display: block; height: 190px; margin-bottom: 14px; border-radius: 14px; background: var(--plocha-2); overflow: hidden; } .kopa > span { position: absolute; top: 20px; left: calc(50% - 52px + (var(--i) - 1) * 46px); width: 104px; aspect-ratio: 2 / 3; border-radius: 10px; box-shadow: var(--tien); transform: rotate(calc((var(--i) - 1) * 5deg)); transition: transform 0.25s var(--plynule); } .zoznamy button:hover .kopa > span { transform: translateY(-6px) rotate(calc((var(--i) - 1) * 7deg)); }
  em { display: grid; place-items: center; height: 100%; color: var(--text-3); } b, small { display: block; } b { font: 750 17px/1.3 var(--pismo-titul); } small { font-size: 13.5px; color: var(--text-3); }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; }
</style>
