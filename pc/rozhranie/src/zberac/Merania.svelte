<script lang="ts">
  import Cislo from './Cislo.svelte'
  import Meradlo from './Meradlo.svelte'
  import OznamServera from './OznamServera.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import Znak from './Znak.svelte'
  import type { Merania } from './most'
  import { chod, krabicka } from './stav.svelte'
  let { obsah: o }: { obsah: Merania } = $props()
</script>

<div class="stranka">
  <div class="hlava"><h1 tabindex="-1">Merania</h1>{#if o.riadky}<p>Každá krabička si po novej verzii sama zmeria teplotu, výkon videa, zvuk a obraz. Tu je posledný dokončený výsledok každej z nich.</p>{/if}</div>
  {#if !o.riadky}
    <PrazdnaStrana nadpis="Zatiaľ žiadne meranie" text="Krabička sa zmeria sama, keď ju 10 minút nikto nepoužíva. Výsledok tu bude asi o štvrť hodiny." />
  {:else}
    <OznamServera />
    {#each o.teraz as t (t.nadpis)}
      {#if t.znak}<div class="oznam" class:cerveny={t.znak === 'zasah'}><Znak meno={t.znak} /><p><b>{t.nadpis}</b> {t.text}</p></div>
      {:else}<p class="tlmene" style="margin-bottom:14px">{t.text}</p>{/if}
    {/each}
    <div class="karta"><table><colgroup><col style="width:23%" /><col style="width:11%" /><col style="width:17%" /><col style="width:13%" /><col /><col style="width:10%" /></colgroup>
      <thead><tr><th>Krabička</th><th>Hodnotenie</th><th>Najvyššia teplota</th><th>Video HEVC 1080p</th><th>Prečo</th><th>Zmerané</th></tr></thead>
      <tbody>{#each o.riadky as r (r.c)}{@const k = krabicka(r.c)}
        <tr class="klik" onclick={() => chod('krabicka', r.c)}>
          <td><div class="meno"><Cislo c={r.c} male /><button onclick={(e) => { e.stopPropagation(); chod('krabicka', r.c) }}>{k?.nazov ?? ''}{#if k?.popis}<span class="tlmene" style="font-weight:450"> · {k.popis}</span>{/if}</button></div></td>
          {#if r.preco}
            <td>{#if r.znamka}<span class="znamka {r.znamka.farba ? `s-${r.znamka.farba}` : ''}">{r.znamka.text}</span>{:else}–{/if}</td>
            <td><div class="stlpik cisla"><span style="width:44px">{r.tmax == null ? '–' : `${r.tmax} °C`}</span><Meradlo t={r.tmax ?? null} /></div></td>
            <td class="cisla">{#if r.hevc == null}–{:else}{r.hevc} <span class="tlmene">snímok/s</span>{#if r.hevc < 24}<br /><span style="font-size:13px"><StavSlovo znak="pozor" text="menej ako 24" /></span>{/if}{/if}</td>
            <td>{r.preco}</td><td class="cisla tlmene">{r.kedy}</td>
          {:else}<td colspan="5" class="tlmene">Zatiaľ nemá dokončené meranie.</td>{/if}
        </tr>{/each}</tbody></table>
      <p class="pozn">Hodnotenie sa počíta automaticky z teploty, výkonu videa, zvuku a chýb. Film potrebuje 24 snímok za sekundu. Kliknutím na riadok otvoríš všetky výsledky krabičky.</p></div>
    <section class="cast"><h2>Koľko sa meralo</h2><div class="karta"><table><thead><tr><th>Krabička</th><th class="c">Meraní spolu</th><th class="c">Dnes</th><th class="c">Dokončených</th><th class="c">Miesto na disku</th></tr></thead>
      <tbody>{#each o.statistika as s (s.c)}<tr><td><div class="meno"><Cislo c={s.c} male />{krabicka(s.c)?.nazov ?? ''}</div></td><td class="c">{s.spolu}</td><td class="c">{s.dnes}</td><td class="c">{s.dokoncenych}</td><td class="c">{s.miesto}</td></tr>{/each}</tbody></table></div></section>
  {/if}
</div>
