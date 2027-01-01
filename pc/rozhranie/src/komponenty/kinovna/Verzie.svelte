<script module lang="ts">
  export interface VerziaTitulu { id: string; nazov: string; udaj: string; zvuk: string; titulky: string; /** súbor je a účet ho smie prehrať */ ide?: boolean }
</script>

<script lang="ts">
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  /** Súbory jedného filmu: kvalita, zvuk a titulky, každý sa dá pustiť zvlášť. */
  let { verzie, hraj, stiahni }: { verzie: VerziaTitulu[]; hraj: (v: VerziaTitulu) => void; stiahni?: (v: VerziaTitulu) => void } = $props()
</script>

<section>
  <h2>Verzie</h2>
  <ul class="verzie">{#each verzie as v (v.id)}
    <li><span><b>{v.nazov}</b><small>{v.udaj}</small></span><span>{#if v.zvuk}<small>Zvuk</small>{v.zvuk}{/if}</span><span>{#if v.titulky}<small>Titulky</small>{v.titulky}{/if}</span>
      <span class="akcie2"><button class="tl" disabled={v.ide === false} onclick={() => hraj(v)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{#if stiahni}<button class="tl ikona" onclick={() => stiahni(v)} aria-label={`Stiahnuť verziu ${v.nazov}`} title={S.stiahnut}><Ikona meno="stiahnut" v={18} /></button>{/if}</span></li>{/each}</ul>
</section>

<style>
  li { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.5fr) minmax(0, 1fr) auto; gap: 22px; align-items: center; padding: 13px 14px 13px 18px; border-radius: 14px; background: var(--plocha); font-size: 14.5px; } li + li { margin-top: 6px; } .akcie2 { display: flex; gap: 6px; }
  b, small { display: block; } b { font-weight: 680; font-size: 16px; } small { font-size: 13px; color: var(--text-3); } .tl:disabled { opacity: 0.45; cursor: default; }
  @media (max-width: 900px) { li { grid-template-columns: minmax(0, 1fr) auto; } li > span:nth-child(2), li > span:nth-child(3) { display: none; } }
</style>
