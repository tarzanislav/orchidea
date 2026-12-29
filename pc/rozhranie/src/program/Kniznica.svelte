<script lang="ts">
  /* Filmy alebo seriály z IPTV: vľavo hľadanie a kategórie, vpravo plagáty. Kreslia sa len riadky, ktoré je vidieť. */
  import { onMount, untrack } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import type { DruhVod } from './most'
  import { app } from './stav.svelte'
  import Titul from './Titul.svelte'
  import TitulKarta from './TitulKarta.svelte'
  import { RADENIE, nacitajKategorie, obnovVidene, plagaty, titulNa, ukaz, vod, vyberZ, znovaPlagaty, type Moje } from './vod.svelte'
  let { druh }: { druh: DruhVod } = $props()
  const k = $derived(vod[druh])
  const vsetky = $derived(druh === 'film' ? 'Všetky filmy' : 'Všetky seriály')
  const moje = $derived<[Moje, string, 'hviezda' | 'zalozka' | 'hrat', number][]>(([['oblubene', 'Obľúbené', 'hviezda', k.kategorie?.oblubene ?? 0], ['chcem', 'Chcem vidieť', 'zalozka', k.kategorie?.chcem ?? 0], ['rozpozerane', 'Rozpozerané', 'hrat', k.kategorie?.rozpozerane ?? 0]] as [Moje, string, 'hviezda' | 'zalozka' | 'hrat', number][]).filter(([id, , , n]) => n || id === k.moje))
  const nadpis = $derived(k.hladat.trim() ? `Nájdené pre „${k.hladat.trim()}“` : k.moje ? moje.find(([id]) => id === k.moje)?.[1] : (k.kategorie?.kategorie.find((x) => x.id === k.kategoria)?.meno ?? vsetky))
  const cislo = (n: number) => n.toLocaleString('sk')

  /* mriežka */
  const MEDZERA = 18, OKRAJ = 24, TEXT = 66, RIADOK = 22
  let platno: HTMLElement | undefined = $state()
  let w = $state(0), h = $state(0)
  const vStlpcoch = $derived(Math.max(1, Math.floor((w - 2 * OKRAJ + MEDZERA) / (158 + MEDZERA))))
  const sirka = $derived((w - 2 * OKRAJ - MEDZERA * (vStlpcoch - 1)) / vStlpcoch)
  const vyska = $derived(sirka * 1.5 + TEXT + RIADOK)
  const riadkov = $derived(Math.ceil((k.celkom ?? 0) / vStlpcoch))
  const prvy = $derived(Math.max(0, Math.floor(k.posun / vyska) - 1))
  const posledny = $derived(Math.min(riadkov, Math.ceil((k.posun + h) / vyska) + 1))
  const od = $derived(prvy * vStlpcoch), po = $derived(Math.min(k.celkom ?? 0, posledny * vStlpcoch))
  const vidno = $derived(Array.from({ length: Math.max(0, po - od) }, (_, i) => od + i))
  $effect(() => { if (w && k.celkom !== null) { const [a, b] = [od, po]; untrack(() => ukaz(druh, a, b)) } })
  /* Pri rýchlom posune sa plagáty pýtajú, až keď sa zoznam na chvíľu zastaví. */
  $effect(() => {
    const kluce = vidno.map((i) => titulNa(druh, i)).filter((t) => t?.plagat).map((t) => t!.kluc)
    void app.stahovanie
    const c = setTimeout(() => void plagaty(kluce), 120)
    return () => clearTimeout(c)
  })
  /* Zmenu v programe spozná podľa toho, čo je vo fronte a čo sa sťahuje, nie podľa percent. */
  const odtlacok = $derived(JSON.stringify([app.stahovanie?.navrh.map((p) => p.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav])]))
  let stary = ''
  $effect(() => {
    void app.stahovanie
    const o = odtlacok
    untrack(() => {
      znovaPlagaty()
      if (k.nacitava || k.kategorie?.nacitava || (stary && o !== stary)) void obnovVidene(druh, od, po)
      stary = o
    })
  })
  onMount(() => {
    if (!k.kategorie) void nacitajKategorie(druh)
    if (k.celkom === null) vyberZ(druh, {})
  })
  /* Po návrate z podrobností je zoznam na tom istom mieste a zameraný je ten istý titul. */
  function spat() {
    const kluc = app.titul?.kluc
    app.titul = null
    requestAnimationFrame(() => document.getElementById(`t-${kluc}`)?.focus({ preventScroll: true }))
  }
  /* Šírka sa pri otvorení stránky zistí až po prvom vykreslení, miesto v zozname sa preto vráti až potom. */
  const zaciatok = untrack(() => k.posun)
  const naMiesto = (n: HTMLElement) => { platno = n; if (zaciatok) { k.posun = zaciatok; requestAnimationFrame(() => (n.scrollTop = zaciatok)) } }

  // svelte-ignore state_referenced_locally – pole si pamätá text od poslednej návštevy
  let text = $state(k.hladat)
  let cakaj: ReturnType<typeof setTimeout>
  function hladaj(hned = false) {
    clearTimeout(cakaj)
    cakaj = setTimeout(() => { if (text.trim() !== k.hladat.trim()) { app.titul = null; vyberZ(druh, { hladat: text, kategoria: null, moje: null }) } }, hned ? 0 : 400)
  }
  function vyber(z: { kategoria?: string | null; moje?: Moje | null }) {
    clearTimeout(cakaj); text = ''; app.titul = null
    vyberZ(druh, { kategoria: null, moje: null, hladat: '', ...z })
    platno?.scrollTo(0, 0)
  }
  const jeVyber = (id: string | null, m: Moje | null = null) => !k.hladat.trim() && k.kategoria === id && k.moje === m
</script>

<div class="dve">
  <nav class="ponuka" aria-label={druh === 'film' ? 'Kategórie filmov' : 'Kategórie seriálov'}>
    <label class="pole"><Ikona meno="hladat" v={17} /><input id="hladat-titul" bind:value={text} oninput={() => hladaj()} onkeydown={(e) => { if (e.key === 'Enter') hladaj(true); else if (e.key === 'Escape' && text) { e.stopPropagation(); text = ''; hladaj(true) } }} placeholder={druh === 'film' ? 'Hľadať film' : 'Hľadať seriál'} aria-label={druh === 'film' ? 'Hľadať film' : 'Hľadať seriál'} />{#if text}<button onclick={() => { text = ''; hladaj(true) }} aria-label="Zmazať hľadanie" title="Zmazať hľadanie"><Ikona meno="x" v={16} /></button>{/if}</label>
    <div class="posuv">
      <button aria-current={jeVyber(null) ? 'true' : undefined} onclick={() => vyber({})}><Ikona meno={druh} v={19} /><span class="jeden">{vsetky}</span>{#if k.kategorie}<small class="cisla">{cislo(k.kategorie.vsetky)}</small>{/if}</button>
      {#if moje.length}<h2>Moje</h2>{#each moje as [id, n, i, p] (id)}<button aria-current={jeVyber(null, id) ? 'true' : undefined} onclick={() => vyber({ moje: id })}><Ikona meno={i} v={19} /><span class="jeden">{n}</span><small class="cisla">{cislo(p)}</small></button>{/each}{/if}
      {#if k.kategorie?.kategorie.length}<h2>Kategórie</h2>{#each k.kategorie.kategorie as x (x.id)}<button class="kat" aria-current={jeVyber(x.id) ? 'true' : undefined} onclick={() => vyber({ kategoria: x.id })} title={x.meno}><span class="jeden">{x.meno}</span>{#if x.pocet !== null}<small class="cisla">{cislo(x.pocet)}</small>{/if}</button>{/each}{/if}
    </div>
  </nav>

  {#if app.titul}{#key app.titul.kluc}<Titul zaklad={app.titul} spat={spat} />{/key}{/if}
    <!-- Zoznam pod podrobnosťami ostáva, aby bol po návrate na tom istom mieste. -->
    <section class:pod={app.titul} inert={!!app.titul}>
      <div class="hlava"><h1 class="jeden">{nadpis}</h1>{#if k.celkom !== null && !k.nacitava}<span class="tlmene cisla">{cislo(k.celkom)}</span>{/if}<span class="volno"></span>
        <label class="vyber"><span class="skryte">Zoradiť</span><select id="radenie" value={k.radenie} onchange={(e) => { vyberZ(druh, { radenie: e.currentTarget.value }); platno?.scrollTo(0, 0) }}>{#each RADENIE as [id, n] (id)}<option value={id}>{n}</option>{/each}</select><Ikona meno="dole" v={15} /></label></div>
      {#if k.celkom}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex – zoznam sa posúva aj šípkami -->
        <div class="platno posuv" use:naMiesto bind:clientWidth={w} bind:clientHeight={h} onscroll={(e) => { if (w) k.posun = e.currentTarget.scrollTop }} role="region" aria-label={nadpis} tabindex="0">
          <div class="vsetko" style:height={`${riadkov * vyska + 8}px`}>
            {#each vidno as i (i)}{@const t = titulNa(druh, i)}
              <div class="miesto" style:width={`${sirka}px`} style:transform={`translate(${OKRAJ + (i % vStlpcoch) * (sirka + MEDZERA)}px, ${Math.floor(i / vStlpcoch) * vyska + 6}px)`}>{#if t}<TitulKarta {t} otvor={() => (app.titul = t)} />{:else}<span class="caka"></span>{/if}</div>{/each}
          </div>
        </div>
      {:else}<div class="prazdno">
        {#if k.chyba}<Kresba meno="bez-internetu" v={170} /><p>{k.chyba}</p><button class="tl" onclick={() => { void nacitajKategorie(druh, true); vyberZ(druh, {}, true) }}>Skúsiť znova</button>
        {:else if k.celkom === null || k.nacitava}<Kresba meno="nacitavam-program" v={170} /><p class="bezi">Načítavam {druh === 'film' ? 'filmy' : 'seriály'} …</p>
        {:else if k.hladat.trim()}<Kresba meno="nic-sa-nenaslo" v={170} /><p>Taký {druh === 'film' ? 'film' : 'seriál'} tu nie je. Skús kratšie slovo.</p><button class="tl" onclick={() => vyber({})}>Zobraziť všetko</button>
        {:else}<Kresba meno={k.moje === 'oblubene' ? 'oblubene-prazdne' : 'zoznam-prazdny'} v={170} /><p>Tu zatiaľ nič nie je.</p><button class="tl" onclick={() => vyber({})}>Zobraziť všetko</button>{/if}
      </div>{/if}
    </section>
</div>

<style>
  .dve { display: grid; grid-template-columns: 252px minmax(0, 1fr); height: 100%; }
  .ponuka { display: flex; flex-direction: column; min-height: 0; padding: 14px 0 0 12px; background: var(--panel); box-shadow: inset -1px 0 0 var(--ciara); }
  .pole { width: auto; min-width: 0; height: 40px; margin: 0 12px 10px 0; padding: 0 10px 0 12px; } .pole input { flex: 1; min-width: 0; } .pole button { display: grid; padding: 4px; border-radius: 6px; }
  .ponuka .posuv { flex: 1; min-height: 0; padding: 0 8px 16px 0; } h2 { margin: 16px 12px 6px; font: 650 13.5px var(--pismo); color: var(--text-2); }
  .posuv > button { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; font-size: 14.5px; color: var(--text-2); } .posuv > .kat { min-height: 36px; } .posuv > button:hover { background: var(--plocha); color: var(--text); } .posuv > button span { flex: 1; } .posuv > button small { font-size: 13px; font-weight: 550; color: inherit; }
  .posuv > [aria-current] { background: var(--akcent-jemny) !important; color: var(--akcent-text) !important; }
  .dve > :global(.titul), section { grid-area: 1 / 2; } .pod { visibility: hidden; }
  section { display: flex; flex-direction: column; min-width: 0; min-height: 0; } .hlava { display: flex; align-items: center; gap: 14px; margin: 0; padding: 14px 24px 12px; } h1 { font-size: 26px; } .volno { flex: 1; }
  .vyber { position: relative; flex: none; display: flex; align-items: center; } .vyber :global(svg) { position: absolute; right: 13px; pointer-events: none; }
  .platno { flex: 1; min-height: 0; overflow-x: hidden; } .platno:focus-visible { outline: none; } .vsetko { position: relative; } .miesto { position: absolute; left: 0; top: 0; } .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); }
  .prazdno { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; padding: 24px; text-align: center; font-size: 17px; color: var(--text-2); } .bezi { animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } }
  @media (max-width: 900px) { .dve { grid-template-columns: 190px minmax(0, 1fr); } }
</style>
