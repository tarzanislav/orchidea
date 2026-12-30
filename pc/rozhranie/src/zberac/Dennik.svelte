<script lang="ts">
  import OznamServera from './OznamServera.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import Znak from './Znak.svelte'
  import type { Dennik } from './most'
  import { meno, nacitaj, okno, type Filter } from './stav.svelte'
  let { obsah: o }: { obsah: Dennik } = $props()
  const FILTRE: [Filter, string][] = [['vsetko', 'Všetko'], ['dolezite', 'Dôležité'], ['aktualizacie', 'Aktualizácie'], ['merania', 'Merania'], ['vyvoj', 'Pre vývoj']]
  const vyber = $derived(okno.filter !== 'vsetko' || !!okno.krabicka || !!okno.hladaj.trim())
  /** Písmená bez dĺžňov a mäkčeňov; dĺžka sa nemení, aby sedelo miesto zvýraznenia. */
  const holy = (t: string) => [...t].map((z) => z.normalize('NFD')[0].toLowerCase()[0]).join('')
  function casti(t: string): [string, string, string] {
    const h = holy(okno.hladaj.trim()), i = h ? holy(t).indexOf(h) : -1
    return i < 0 ? [t, '', ''] : [t.slice(0, i), t.slice(i, i + h.length), t.slice(i + h.length)]
  }
  let cas: ReturnType<typeof setTimeout>
  /* pri písaní sa čaká na krátku prestávku */
  function pis() { clearTimeout(cas); cas = setTimeout(nacitaj, 120) }
  function filtruj(f: Filter) { okno.filter = f; void nacitaj() }
  function zrus() { okno.filter = 'vsetko'; okno.krabicka = okno.hladaj = ''; void nacitaj() }
</script>

<div class="stranka">
  <div class="hlava"><h1 tabindex="-1">Denník</h1><p>Čo sa stalo a kedy, od najnovšieho. „Pre vývoj“ sú technické záznamy, ktoré za teba čítajú tvorcovia systému – nie sú to úlohy pre teba.</p></div>
  <OznamServera />
  <div class="hlava" style="margin-bottom:14px">
    <div class="pilulky" role="group" aria-label="Druh záznamov">{#each FILTRE as [f, t] (f)}<button class="pilulka" aria-pressed={okno.filter === f} onclick={() => filtruj(f)}>{t}</button>{/each}</div><span class="volno"></span>
    <select aria-label="Krabička" bind:value={okno.krabicka} onchange={() => nacitaj()}><option value="">Všetky krabičky</option>{#each okno.stav?.krabicky ?? [] as k (k.c)}<option value={String(k.c)}>{meno(k)}</option>{/each}</select>
    <label class="pole"><Znak meno="hladat" /><input type="search" placeholder="Hľadať v denníku" aria-label="Hľadať v denníku" bind:value={okno.hladaj} oninput={pis} /></label>
  </div>
  <div class="karta">
    {#if o.riadky.length}
      <ol class="dennik">
        {#each o.riadky as r, i (i)}
          {@const [pred, najdene, po] = casti(r.text)}
          {#if r.den !== o.riadky[i - 1]?.den}<li class="den">{r.den}</li>{/if}
          <li><time>{r.cas}</time><span class="s-{r.znak === 'bodka' ? 'vypnuta' : r.znak}"><Znak meno={r.znak} /></span><p>{#if r.c != null}<b>{String(r.c).padStart(2, '0')}</b>{' · '}{/if}{pred}{#if najdene}<mark>{najdene}</mark>{/if}{po}{#if r.kolkokrat > 1}<small>{' '}· {r.kolkokrat}×</small>{/if}{#if r.vyvoj}<small>{' '}· pre vývoj</small>{/if}</p></li>
        {/each}
      </ol>
      <p class="pozn">{o.pozn}</p>
    {:else if vyber}
      <div class="prazdne"><h2>Nič sa nenašlo</h2><p>{okno.hladaj.trim() ? `Žiadny záznam neobsahuje „${okno.hladaj.trim()}“.` : 'Tomuto výberu nezodpovedá žiadny záznam.'} Skús iné slovo alebo zruš výber.</p><button class="tl" onclick={zrus}>Zrušiť výber</button></div>
    {:else}<PrazdnaStrana nadpis="Denník je zatiaľ prázdny" text={o.bez_krabiciek ? 'Prvý záznam pribudne, keď sa ozve prvá krabička.' : 'Za posledné dva dni nič nepribudlo.'} />{/if}
  </div>
</div>
