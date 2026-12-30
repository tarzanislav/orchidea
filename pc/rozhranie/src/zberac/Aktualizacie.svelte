<script lang="ts">
  import Cislo from './Cislo.svelte'
  import Fakty from './Fakty.svelte'
  import OznamServera from './OznamServera.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import Priebeh from './Priebeh.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import Znak from './Znak.svelte'
  import type { Aktualizacie } from './most'
  import { chod, krabicka, urob } from './stav.svelte'
  let { obsah: o }: { obsah: Aktualizacie } = $props()
</script>

{#snippet pocitac()}
  <div class="karta"><h2>Zberač na tomto počítači</h2><Fakty fakty={o.pocitac.fakty} />
    {#if o.pocitac.nova}<div class="riadok" style="margin-top:14px"><button class="tl hlavne" onclick={() => urob('instaluj')}>Nainštalovať novú verziu teraz</button><span class="tlmene male">{o.pocitac.nova}</span></div>{/if}</div>
{/snippet}

<div class="stranka">
  <div class="hlava"><h1 tabindex="-1">Aktualizácie</h1><p>Krabičky aj zberač sa aktualizujú samy. Verzia sa volá podľa dňa a času, kedy vznikla.</p></div>
  {#if !o.krabicky.length}
    <div class="dve">{@render pocitac()}<div class="karta"><PrazdnaStrana nadpis="Žiadna krabička, žiadne aktualizácie" text="Keď sa pripojí prvá krabička, uvidíš tu jej verziu a históriu." /></div></div>
  {:else}
    <OznamServera />
    <div class="dve"><div class="stlpec">
      <div class="karta"><div class="nad"><h2>Kto má akú verziu</h2><span class="volno"></span>{#if o.pocet}<span class="tlmene male cisla">{o.pocet}</span>{/if}</div>
        <table><thead><tr><th>Krabička</th><th>Verzia</th><th>Stav</th></tr></thead>
          <tbody>{#each o.krabicky as k (k.c)}<tr class="klik" onclick={() => chod('krabicka', k.c)}><td><div class="meno"><Cislo c={k.c} male /><button onclick={(e) => { e.stopPropagation(); chod('krabicka', k.c) }}>{krabicka(k.c)?.nazov ?? ''}</button></div></td><td class="cisla">{k.verzia ?? '–'}</td><td><StavSlovo znak={k.znak} text={k.text} /></td></tr>{/each}</tbody></table>
        <p class="pozn">{o.pozn}</p></div>
      {@render pocitac()}</div>
      <div class="stlpec"><div class="karta"><h2>Posledné aktualizácie</h2><Priebeh zoznam={o.posledne} prazdne="Zatiaľ žiadna aktualizácia po sieti." /></div></div></div>
    <section class="cast dve">
      <div class="karta"><h2>Zapísané pamäťové karty</h2>
        <ol class="casova zapisane cisla">{#each o.karty as k, i (i)}<li><time>{k.kedy}</time><span>{k.disk}{#if k.meno}{' pre '}<b>{k.meno}</b>{/if}<small>{k.pozn}</small></span>{#if k.stav}<StavSlovo znak={k.stav.znak} text={k.stav.text} />{/if}</li>
          {:else}<li style="display:block" class="tlmene">Na tomto počítači sa zatiaľ žiadna karta nezapísala.</li>{/each}</ol>
        <p class="pozn">Karty zapisuje program ORCHIDEA Zapisovač. Odtlačok obrazu a označenie disku sú v exporte.</p></div>
      <div class="karta"><h2>Stiahnuté obrazy kariet</h2>
        {#if o.obrazy}<Fakty fakty={o.obrazy} /><div class="riadok" style="margin-top:14px"><button class="tl tiche" onclick={() => urob('otvor', { co: 'obrazy' })}><Znak meno="priecinok" />Otvoriť priečinok obrazov</button></div>{:else}<p class="tlmene">Zatiaľ žiadny.</p>{/if}
        <p class="pozn">Zberač ich sťahuje sám, aby bol nový obraz pripravený na zápis karty.</p></div>
    </section>
  {/if}
</div>
