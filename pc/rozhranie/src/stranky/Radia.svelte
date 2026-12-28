<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import RadioKarta from '../komponenty/RadioKarta.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S } from '../lib/slovnik'
  import { app, oznam } from '../lib/stav.svelte'
  import { radia, type Radio } from '../lib/udaje'
  /** Rádiá: najprv slovenské a české, potom svetové. Téma a krajina sa dajú spojiť, vlastnú stanicu pridá adresa prúdu. */
  let krajina = $state('Všetky'), tema = $state<string[]>([]), bez = $state(false)
  let pridava = $state(false), nazov = $state(''), adresa = $state('')
  const vsetky = $derived([...app.vlastneRadia, ...radia])
  const moje = $derived(vsetky.filter((r) => (krajina === 'Všetky' || r.krajina === krajina) && (!tema.length || r.temy.some((t) => tema.includes(t))) && (!bez || r.znaky.includes('bez reklám'))))
  const casti = $derived((['Slovensko', 'Česko', 'Svet'] as Radio['krajina'][]).map((k) => [k, moje.filter((r) => r.krajina === k)] as const).filter(([, z]) => z.length))
  const NAZOV: Record<string, string> = { Slovensko: 'Slovenské', Česko: 'České', Svet: 'Zo sveta' }
  const chyba = $derived(!adresa.trim() ? '' : /^https?:\/\/\S+\.\S+/.test(adresa.trim()) ? '' : 'Adresa má začínať https:// alebo http://')
  const zameraj = (n: HTMLInputElement) => n.focus()
  function pridaj(e: Event) {
    e.preventDefault()
    if (!nazov.trim() || !adresa.trim() || chyba) return
    app.vlastneRadia = [...app.vlastneRadia, { id: `v${Date.now()}`, nazov: nazov.trim(), krajina: krajina === 'Všetky' ? 'Slovensko' : (krajina as Radio['krajina']), temy: ['Moje'], hra: '', farba: '#5a6472', kvalita: '', znaky: 'pridané tebou' }]
    oznam(`${nazov.trim()}: pridané`)
    pridava = false; nazov = ''; adresa = ''
  }
</script>

<div class="stranka">
  <div class="hlava"><h1>Rádiá</h1><span class="tlmene cisla">{moje.length}</span><span class="volno"></span>
    <button class="prep" role="switch" aria-checked={bez} onclick={() => (bez = !bez)}><i></i>Bez reklám</button>
    <Vyber nazov="Téma" viac vpravo moznosti={[...new Set(vsetky.flatMap((r) => r.temy))].sort((x, y) => x.localeCompare(y, 'sk'))} vybrane={tema} zmen={(v) => (tema = v)} />
    <button class="tl" aria-expanded={pridava} onclick={() => (pridava = !pridava)}><Ikona meno="plus" v={18} />Pridať rádio</button></div>
  {#if pridava}<form onsubmit={pridaj}><label><span>Názov</span><span class="pole"><input id="radio-nazov" use:zameraj bind:value={nazov} placeholder="Moje rádio" /></span></label><label class="sir"><span>Adresa prúdu</span><span class="pole"><input id="radio-adresa" bind:value={adresa} placeholder="https://…" aria-describedby="radio-chyba" /></span></label><button class="tl hlavne" disabled={!nazov.trim() || !adresa.trim() || !!chyba}>Pridať</button><button type="button" class="tl tiche" onclick={() => (pridava = false)}>Zavrieť</button><p id="radio-chyba">{chyba || 'Adresu nájdeš na stránke rádia, zvyčajne pri odkaze pre prehrávače.'}</p></form>{/if}
  <div class="pilulky">{#each ['Všetky', 'Slovensko', 'Česko', 'Svet'] as k (k)}<button class="pilulka" aria-pressed={krajina === k} onclick={() => (krajina = k)}>{NAZOV[k] ?? k}</button>{/each}</div>
  {#each casti as [k, z] (k)}<section><h2>{NAZOV[k]} <span class="cisla">{z.length}</span></h2><div class="radia">{#each z as r (r.id)}<RadioKarta {r} />{/each}</div></section>
  {:else}<Prazdne ikona="radio" nadpis="Také rádio tu nie je" text="Skús inú tému alebo krajinu, prípadne ho pridaj adresou."><button class="tl" onclick={() => { krajina = 'Všetky'; tema = []; bez = false }}>{S.vsetko}</button></Prazdne>{/each}
</div>

<style>
  .pilulky { margin-bottom: 20px; } section + section { margin-top: 28px; } h2 { margin-bottom: 11px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 16px; color: var(--text-3); }
  form { display: flex; flex-wrap: wrap; align-items: end; gap: 10px 12px; margin-bottom: 18px; padding: 16px 18px; border-radius: 16px; background: var(--plocha); } form label { display: grid; gap: 6px; font-weight: 600; font-size: 14px; } .sir { flex: 1; min-width: 240px; } .sir .pole { width: 100%; } .pole { background: var(--plocha-2); } form p { flex-basis: 100%; font-size: 13.5px; color: var(--text-2); }
  .prep { display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 14px 0 10px; border-radius: 11px; font-weight: 600; font-size: 14px; } .prep:hover { background: var(--plocha-2); } .prep i { width: 36px; height: 22px; border-radius: 11px; background: var(--ciara-2); transition: background-color 0.18s; } .prep i::before { content: ''; display: block; width: 16px; height: 16px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .prep[aria-checked='true'] i { background: var(--akcent); } .prep[aria-checked='true'] i::before { transform: translateX(14px); }
</style>
