<script lang="ts">
  import { app, otvor } from '../lib/stav.svelte'
  import type { Titul } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  let { t, sirka }: { t: Titul; sirka?: number } = $props()
  const uid = $props.id()
</script>

<button class="karta" style:width={sirka ? `${sirka}px` : null} onclick={() => { app.prelet = uid; otvor(t) }}>
  <span class="plagat" class:bez={!app.ano.plagaty} style:view-transition-name={app.prelet === uid ? 'plagat' : null}>
    {#if app.ano.plagaty}<Obraz scena={t.scena} paleta={t.paleta} />{/if}
    <span class="meno">{t.nazov}</span>
    {#if t.nove}<span class="znacka">Nové</span>{/if}
    {#if app.chcem.includes(t.id)}<span class="roh"><Ikona meno="zalozkaplna" v={16} /></span>{/if}
    {#if app.pozrete.includes(t.id)}<span class="roh videl" title="Pozreté"><Ikona meno="fajka" v={15} /></span>{/if}
    {#if t.priebeh}<span class="priebeh"><i style:width={`${t.priebeh * 100}%`}></i></span>{/if}
  </span>
  <span class="nazov jeden">{t.nazov}</span>
  <span class="male tlmene jeden">{t.rok} · {t.druh === 'serial' ? t.dlzka : t.zaner[0]}</span>
</button>

<style>
  .karta { display: flex; flex-direction: column; border-radius: var(--r-stred); }
  .plagat { position: relative; aspect-ratio: 2 / 3; border-radius: var(--r-stred); overflow: hidden; margin-bottom: 9px; transition: transform 0.25s var(--plynule), box-shadow 0.25s; }
  .karta:hover .plagat { transform: translateY(-4px); box-shadow: var(--tien); }
  .meno {
    position: absolute; inset: auto 0 0; padding: 46px 14px 16px; color: #fff; text-align: center;
    font: 850 19px/1.08 var(--pismo-titul); letter-spacing: -0.01em; text-wrap: balance;
    background: linear-gradient(transparent, rgb(5 10 22 / 0.78) 62%);
  }
  .bez { display: grid; align-items: center; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); } .bez .meno { position: static; padding: 14px; background: none; }
  .nazov { font-weight: 600; }
  .znacka { position: absolute; top: 9px; left: 9px; padding: 2px 9px; border-radius: 9px; background: #fff; color: #1a1430; font-size: 13px; font-weight: 700; }
  .roh { position: absolute; top: 9px; right: 9px; display: grid; place-items: center; width: 27px; height: 27px; border-radius: 50%; background: rgb(8 12 26 / 0.72); color: #fff; }
  .priebeh { position: absolute; inset: auto 12px 9px; height: 4px; border-radius: 2px; background: rgb(255 255 255 / 0.32); overflow: hidden; }
  .priebeh i { display: block; height: 100%; background: var(--akcent-nad); border-radius: 2px; }
</style>
