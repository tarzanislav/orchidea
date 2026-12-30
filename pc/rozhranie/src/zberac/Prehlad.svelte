<script lang="ts">
  import Cislo from './Cislo.svelte'
  import KvetStavu from './KvetStavu.svelte'
  import Meradlo from './Meradlo.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import Znak from './Znak.svelte'
  import Zvyraz from './Zvyraz.svelte'
  import type { Prehlad, Tlacidlo, Uloha } from './most'
  import { chod, menoCisla, meno, okno, urob } from './stav.svelte'
  let { obsah: o }: { obsah: Prehlad } = $props()
  const k = $derived(okno.stav?.krabicky ?? [])
  function stlac(t: Tlacidlo) {
    if (t.urob === 'krabicka') chod('krabicka', t.c)
    else if (t.urob === 'nepouzivam') void urob('nepouzivam', { c: t.c, ano: true }, `${menoCisla(t.c!)} je označená ako nepoužívaná.`)
    else void urob(t.urob)
  }
</script>

{#snippet ulohy(zoznam: Uloha[], trieda: 'zasah' | 'vediet')}
  <ul class="ulohy" style="margin-top:8px">
    {#each zoznam as u (u.nadpis)}
      <li class="uloha {trieda}"><Znak meno={trieda === 'zasah' ? 'zasah' : 'info'} /><h3>{u.nadpis}</h3><p><Zvyraz text={u.text} /></p>
        <div class="tlacidla">{#each u.tlacidla as t (t.text)}<button class="tl" class:hlavne={t.hlavne} onclick={() => stlac(t)}>{t.text}</button>{/each}</div></li>
    {/each}
  </ul>
{/snippet}

<div class="stranka">
  {#if !k.length}
    <PrazdnaStrana hlavny nadpis="Zatiaľ sa neozvala žiadna krabička" text="{o.treba.length ? '' : 'Zberač beží a čaká. '}Krabička sa tu objaví sama do minúty po zapnutí."
      kroky={['Zapni krabičku s ORCHIDEA OS.', 'Pripoj ju káblom do tej istej domácej siete ako tento počítač.', 'Počkaj minútu – dostane číslo a zobrazí sa tu.']} />
    {#if o.treba.length}<h2 class="skupina">Treba urobiť</h2>{@render ulohy(o.treba, 'zasah')}{/if}
  {:else}
    <section class="verdikt" aria-labelledby="v1"><KvetStavu stavy={k.map((x) => x.stav)} /><div><h1 id="v1" tabindex="-1">{o.nadpis}</h1><p>{o.veta}</p></div>
      <div class="dnes"><b>{okno.stav?.datum}</b>{okno.stav?.hodiny}{#if o.pocasie?.teplota}<br /><span class="pocasie"><Znak meno={o.pocasie.ikona} />{o.pocasie.teplota} °C, {o.pocasie.text}</span>{/if}</div></section>
    {#if o.treba.length}<h2 class="skupina">Treba urobiť</h2>{@render ulohy(o.treba, 'zasah')}{/if}
    {#if o.vediet.length}<h2 class="skupina">Na vedomie <span>– nemusíš robiť nič</span></h2>{@render ulohy(o.vediet, 'vediet')}{/if}
    <section class="cast"><h2>Krabičky</h2><div class="dlazdice">
      {#each k as x (x.c)}
        <button class="dlazdica {x.stav}" onclick={() => chod('krabicka', x.c)} aria-label="{meno(x)}{x.popis ? `, ${x.popis}` : ''}: {x.slovo}{x.tep != null ? `, ${x.tep} stupňov` : ''}. {x.co}. {x.ver}">
          <Cislo c={x.c} /><h3>{x.nazov}{#if x.popis}<small>{x.popis}</small>{/if}</h3>
          <span class="hodnoty"><span class="teplota cisla">{#if x.tep == null}–{:else}{x.tep} <small>°C</small>{/if}</span><Meradlo t={x.tep} /></span>
          <span class="hodnoty"><StavSlovo znak={x.stav} text={x.slovo} /></span><span class="co">{x.co}</span>
          <span class="ver cisla">{x.ver}</span></button>
      {/each}
    </div></section>
    <section class="cast tri">
      <div class="karta"><h2>Dnes</h2><div class="cisla-dna cisla">{#each o.dnes as d (d.text)}<div><b>{d.cislo}</b><span>{d.text}</span></div>{/each}</div></div>
      <div class="karta">
        {#if o.pocasie}{@const p = o.pocasie}
          <div class="nad"><h2>Počasie</h2><span class="volno"></span>{#if p.stare}<span class="stara"><Znak meno="pozor" />z {p.cas}</span>{:else}<span class="tlmene male">o {p.cas}</span>{/if}</div>
          <div class="pocasie-teraz"><Znak meno={p.ikona} /><b>{p.teplota ?? '–'} °C</b><span>{p.text}{#if p.detail}<br /><span class="tlmene male">{p.detail}</span>{/if}</span></div>
          <ul class="pocasie-dni cisla">{#each p.dni as d (d.den)}<li><span>{d.den}</span><span>{d.text}</span><span>{d.teploty}</span></li>{/each}</ul>
        {:else}<h2>Počasie</h2><p class="tlmene">Zatiaľ žiadne údaje. Sťahuje ho server zberača päťkrát denne.</p>{/if}
      </div>
      <div class="karta">
        <div class="nad"><h2>Správa od vývoja</h2><span class="volno"></span>{#if o.sprava?.kedy}<span class="tlmene male">{o.sprava.kedy}</span>{/if}</div>
        {#if o.sprava}<ul class="sprava">{#each o.sprava.riadky as r, i (i)}<li>{r}</li>{/each}</ul>{:else}<p class="tlmene">Zatiaľ žiadna správa neprišla.</p>{/if}
        <p class="pozn">Píše sa dvakrát denne. Aktuálny stav krabičiek je vždy hore, nie tu.</p>
      </div>
    </section>
  {/if}
</div>
