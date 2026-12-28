<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import type { VodTitul } from './most'
  import { vKinovni } from './stav.svelte'
  import { vod } from './vod.svelte'
  let { t, otvor }: { t: VodTitul; otvor: () => void } = $props()
  const farba = $derived.by(() => { let h = 0; for (const c of t.nazov) h = (h * 31 + c.codePointAt(0)!) % 360; return h })
  const obrazok = $derived(vod.plagaty[t.kluc])
</script>

<button class="karta" id={`t-${t.kluc}`} onclick={otvor} title={t.nazov}>
  <span class="plagat" style:--h={farba}>
    {#if obrazok}<img src={obrazok} alt="" />{:else}<span class="meno">{t.nazov}</span>{/if}
    {#if t.stav !== 'nic' || t.stiahnute}<span class="znacka"><Ikona meno={t.stav === 'front' ? 'fajka' : 'stiahnut'} v={14} />{t.stav === 'front' ? 'Na stiahnutie' : t.stav === 'uloha' ? 'Sťahuje sa' : 'Stiahnuté'}</span>{/if}
    <span class="roh">{#if t.oblubene}<i title="Obľúbené"><Ikona meno="plna" v={15} /></i>{/if}{#if t.chcem}<i title="Chcem vidieť"><Ikona meno="zalozkaplna" v={15} /></i>{/if}{#if t.pozrete}<i class="videl" title="Pozreté"><Ikona meno="fajka" v={15} /></i>{/if}</span>
    {#if t.rozpozerane}<span class="priebeh"><i style:width={`${t.rozpozerane * 100}%`}></i></span>{/if}
  </span>
  <b class="jeden">{t.nazov}</b>
  <small class="jeden">{[t.rok, t.zaner].filter(Boolean).join(' · ') || ' '}</small>
  {#if t.kinovna}<small class="jeden mam">{vKinovni(t.kinovna)}</small>{/if}
</button>

<style>
  .karta { display: block; width: 100%; border-radius: var(--r-stred); }
  .plagat { position: relative; display: block; aspect-ratio: 2 / 3; margin-bottom: 8px; border-radius: var(--r-stred); overflow: hidden; background: linear-gradient(160deg, oklch(48% 0.1 var(--h)), oklch(30% 0.07 calc(var(--h) + 40))); transition: transform 0.2s var(--plynule), box-shadow 0.2s; } .karta:hover .plagat { transform: translateY(-3px); box-shadow: var(--tien); }
  img { display: block; width: 100%; height: 100%; object-fit: cover; } .meno { position: absolute; inset: 0; display: grid; place-content: center; padding: 14px; color: #fff; font: 780 17px/1.2 var(--pismo-titul); text-align: center; text-wrap: balance; overflow-wrap: anywhere; }
  .znacka { position: absolute; left: 8px; bottom: 10px; display: flex; align-items: center; gap: 5px; padding: 3px 9px 3px 7px; border-radius: 8px; background: rgb(10 15 29 / 0.88); color: #fff; font-weight: 700; font-size: 12.5px; }
  .roh { position: absolute; right: 8px; top: 8px; display: flex; gap: 5px; } .roh i { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 8px; background: rgb(10 15 29 / 0.88); color: #fff; } .roh .videl { background: #17693d; }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(0 0 0 / 0.5); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  b, small { display: block; } b { font-weight: 680; font-size: 15px; } small { font-size: 13px; color: var(--text-2); } .mam { font-weight: 650; color: var(--dobre); }
</style>
