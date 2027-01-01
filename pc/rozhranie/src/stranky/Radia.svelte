<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import PridatRadio from '../komponenty/lyra/PridatRadio.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import RadioKarta from '../komponenty/RadioKarta.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S } from '../lib/slovnik'
  import { app, oznam } from '../lib/stav.svelte'
  import { radia, type Radio } from '../lib/udaje'
  /** Rádiá: najprv slovenské a české, potom svetové. Téma a krajina sa dajú spojiť, vlastnú stanicu pridá adresa prúdu. */
  let krajina = $state('Všetky'), tema = $state<string[]>([]), bez = $state(false)
  let pridava = $state(false)
  const vsetky = $derived([...app.vlastneRadia, ...radia])
  const moje = $derived(vsetky.filter((r) => (krajina === 'Všetky' || r.krajina === krajina) && (!tema.length || r.temy.some((t) => tema.includes(t))) && (!bez || r.znaky.includes('bez reklám'))))
  const casti = $derived((['Slovensko', 'Česko', 'Svet'] as Radio['krajina'][]).map((k) => [k, moje.filter((r) => r.krajina === k)] as const).filter(([, z]) => z.length))
  const NAZOV: Record<string, string> = { Slovensko: 'Slovenské', Česko: 'České', Svet: 'Zo sveta' }
  function pridaj(nazov: string, adresa: string) {
    app.vlastneRadia = [...app.vlastneRadia, { id: `v${Date.now()}`, nazov, krajina: krajina === 'Všetky' ? 'Slovensko' : (krajina as Radio['krajina']), temy: ['Moje'], hra: '', farba: '#5a6472', kvalita: '', znaky: 'pridané tebou' }]
    void adresa
    oznam(`${nazov}: pridané`)
    return true
  }
</script>

<div class="stranka">
  <div class="hlava"><h1>Rádiá</h1><span class="tlmene cisla">{moje.length}</span><span class="volno"></span>
    <button class="prep" role="switch" aria-checked={bez} onclick={() => (bez = !bez)}><i></i>Bez reklám</button>
    <Vyber nazov="Téma" viac vpravo moznosti={[...new Set(vsetky.flatMap((r) => r.temy))].sort((x, y) => x.localeCompare(y, 'sk'))} vybrane={tema} zmen={(v) => (tema = v)} />
    <button class="tl" aria-expanded={pridava} onclick={() => (pridava = !pridava)}><Ikona meno="plus" v={18} />Pridať rádio</button></div>
  {#if pridava}<PridatRadio {pridaj} zavri={() => (pridava = false)} />{/if}
  <div class="pilulky">{#each ['Všetky', 'Slovensko', 'Česko', 'Svet'] as k (k)}<button class="pilulka" aria-pressed={krajina === k} onclick={() => (krajina = k)}>{NAZOV[k] ?? k}</button>{/each}</div>
  {#each casti as [k, z] (k)}<section><h2>{NAZOV[k]} <span class="cisla">{z.length}</span></h2><div class="radia">{#each z as r (r.id)}<RadioKarta {r} />{/each}</div></section>
  {:else}<Prazdne ikona="radio" nadpis="Také rádio tu nie je" text="Skús inú tému alebo krajinu, prípadne ho pridaj adresou."><button class="tl" onclick={() => { krajina = 'Všetky'; tema = []; bez = false }}>{S.vsetko}</button></Prazdne>{/each}
</div>

<style>
  .pilulky { margin-bottom: 20px; } section + section { margin-top: 28px; } h2 { margin-bottom: 11px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 16px; color: var(--text-3); }
  .prep { display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 14px 0 10px; border-radius: 11px; font-weight: 600; font-size: 14px; } .prep:hover { background: var(--plocha-2); } .prep i { width: 36px; height: 22px; border-radius: 11px; background: var(--ciara-2); transition: background-color 0.18s; } .prep i::before { content: ''; display: block; width: 16px; height: 16px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .prep[aria-checked='true'] i { background: var(--akcent); } .prep[aria-checked='true'] i::before { transform: translateX(14px); }
</style>
