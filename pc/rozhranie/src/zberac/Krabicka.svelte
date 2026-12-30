<script lang="ts">
  import Cislo from './Cislo.svelte'
  import Fakty from './Fakty.svelte'
  import Graf from './Graf.svelte'
  import Meradlo from './Meradlo.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import Priebeh from './Priebeh.svelte'
  import Server from './Server.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import Znak from './Znak.svelte'
  import type { Krabicka } from './most'
  import { STRANY, chod, farba, meno, okno, urob } from './stav.svelte'
  let { obsah: o }: { obsah: Krabicka | null } = $props()
  const spat = $derived(STRANY.find((s) => s[0] === okno.odkial)?.[1] ?? 'Prehľad')
</script>

<div class="stranka">
  <button class="spat" onclick={() => chod(okno.odkial)}><Znak meno="spat" />{spat}</button>
  {#if !o}
    <PrazdnaStrana hlavny nadpis="Táto krabička v zozname nie je" text="Vráť sa na Prehľad." />
  {:else}
    {@const x = o.krabicka}
    <div class="titul"><Cislo c={x.c} /><h1 tabindex="-1">{x.nazov}<small>{x.popis ? `${x.popis} · ` : ''}{x.co}</small></h1><span class="volno"></span><StavSlovo znak={x.stav} text={x.slovo} /></div>
    {#if o.oznam}<div class="oznam {o.oznam.druh}"><Znak meno={o.oznam.znak} /><p><b>{o.oznam.nadpis}</b> {o.oznam.text}</p></div>{/if}
    <div class="styri">
      <div class="karta"><span>Teplota {o.karty.teraz ? 'teraz' : '– posledná známa'}</span><b class="cisla">{o.karty.teplota == null ? '–' : `${o.karty.teplota} °C`}</b><Meradlo t={o.karty.teplota} popis /></div>
      <div class="karta"><span>Verzia systému</span><b class="cisla">{o.karty.verzia?.text ?? '–'}</b><small>{o.karty.verzia?.pozn ?? 'zatiaľ neznáma'}</small></div>
      <div class="karta"><span>Naposledy sa ozvala</span><b>{o.karty.ozvala?.text ?? '–'}</b><small>{o.karty.ozvala?.pozn ?? 'zatiaľ sa neozvala'}</small></div>
      <div class="karta"><span>{x.server ? 'Beží bez prestávky' : 'Hodnotenie merania'}</span><b>{o.karty.posledna?.text ?? '–'}</b><small>{o.karty.posledna?.pozn ?? (x.server ? 'zatiaľ nevieme odkedy' : 'zatiaľ sa nezmerala')}</small></div>
    </div>
    {#if x.server}<Server server={o.server} aktualizacie={o.aktualizacie} />
    {:else}
      <div class="dve">
        <div class="stlpec">
          <div class="karta">
            {#if o.hra}<div class="nad"><h2>{o.hra.nadpis}</h2><span class="volno"></span><span class="tlmene male">{o.hra.meta}</span></div><Fakty fakty={o.hra.fakty} />
            {:else}<h2>Posledné prehrávanie</h2><p class="tlmene">V denníku zatiaľ žiadne nie je.</p>{/if}
          </div>
          <div class="karta"><h2>Rýchlosť</h2>{#if o.rychlost?.length}<Fakty fakty={o.rychlost} />{:else}<p class="tlmene">Krabička ju zatiaľ neohlásila.</p>{/if}</div>
          <div class="karta prepinac"><button role="switch" aria-checked={!!o.nepouzivana} aria-labelledby="pp" onclick={() => urob('nepouzivam', { c: x.c, ano: !o.nepouzivana })}></button><div id="pp"><b>Teraz ju nepoužívam</b><small>Zberač prestane upozorňovať, že sa neozýva. Po zapnutí krabičky sa prepínač vypne sám.</small></div></div>
        </div>
        <div class="stlpec">
          <div class="karta">
            {#if o.meranie}
              {@const m = o.meranie}
              <div class="nad"><h2>Posledné meranie</h2>{#if m.znamka}<span class="znamka {m.znamka.farba ? `s-${m.znamka.farba}` : ''}">{m.znamka.text}</span>{/if}<span class="volno"></span><span class="tlmene male cisla">{m.meta}</span></div>
              <p style="color:var(--text-2);margin-bottom:12px">{m.preco}</p>
              <Fakty fakty={m.fakty} />
              <div class="riadok" style="margin-top:14px">{#if m.zaznam}<button class="tl" onclick={() => urob('otvor', { co: 'zaznam', c: x.c })}>Otvoriť celý záznam</button>{/if}<button class="tl tiche" onclick={() => urob('otvor', { co: 'meranie', c: x.c })}><Znak meno="priecinok" />Priečinok merania</button></div>
            {:else}<h2>Posledné meranie</h2><p class="tlmene">Zatiaľ žiadne dokončené. Krabička sa zmeria sama, keď ju 10 minút nikto nepoužíva.</p>{/if}
          </div>
          {#if o.iskra}
            <div class="karta graf-obal"><h3>Najvyššia teplota <small>°C, posledných 14 dní</small></h3>
              <Graf trieda="iskra" o={{ popis: 'Najvyššia teplota za 14 dní', jedn: '°C', pasma: true, x: o.iskra.dni, rady: [{ c: x.c, farba: farba(x.c), meno: meno(x), body: o.iskra.body.map((v, i) => [i, v]) }] }} />
              <p class="pozn" style="margin-top:6px">Prerušovaná čiara je cieľ 60 °C, plná strop 70 °C. Porovnanie s ostatnými je v Grafoch.</p></div>
          {/if}
          <div class="karta"><h2>Aktualizácie tejto krabičky</h2><Priebeh zoznam={o.aktualizacie} prazdne="Zatiaľ žiadna aktualizácia po sieti." /></div>
        </div>
      </div>
    {/if}
  {/if}
</div>
