<script lang="ts">
  import type { Snippet } from 'svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  /** Hlavička otvoreného albumu: obal, názov, interpret a čo sa s albumom dá. */
  let { nazov, autor, otvorAutora, udaj, obal, hraj, zarad, oblubeny, oblub, ponuka }: { nazov: string; autor: string; /** výberovka rôznych interpretov odkaz nemá */ otvorAutora?: () => void; udaj: string; obal?: Snippet; hraj: () => void; zarad: () => void; oblubeny: boolean; oblub: () => void; ponuka: (e: MouseEvent) => void } = $props()
</script>

<div class="album"><div class="obal">{#if obal}{@render obal()}{:else}<i><Ikona meno="album" v={72} /></i>{/if}</div>
  <div class="info"><h1>{nazov}</h1><p class="autor">{#if otvorAutora}<button onclick={otvorAutora}>{autor}</button>{:else}{autor}{/if}</p><p class="tlmene">{udaj}</p>
    <div class="tl-rad"><button class="tl hlavne velke" onclick={hraj}><Ikona meno="hrat" />{S.prehrat}</button><button class="tl velke" onclick={zarad}><Ikona meno="zoznam" />Zaradiť na koniec</button>
      <button class="tl ikona velke" aria-pressed={oblubeny} onclick={oblub} aria-label="Obľúbené" title={oblubeny ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={oblubeny ? 'plna' : 'hviezda'} /></button><button class="tl ikona velke" data-ponuka onclick={ponuka} aria-haspopup="menu" aria-label="Možnosti albumu" title="Možnosti"><Ikona meno="viac" /></button></div></div></div>

<style>
  .album { display: grid; grid-template-columns: 232px minmax(0, 1fr); gap: 30px; align-items: end; margin-bottom: 26px; } .obal { position: relative; aspect-ratio: 1; border-radius: 18px; overflow: hidden; background: var(--plocha-2); box-shadow: var(--tien); } .obal > i { display: grid; place-items: center; height: 100%; color: var(--text-3); } .obal > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; }
  .info h1 { font-size: clamp(28px, 3.2vw, 44px); font-weight: 850; text-wrap: balance; } .autor { margin: 6px 0 4px; font: 700 18px var(--pismo-titul); } .autor button:hover { text-decoration: underline; } .tl-rad { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; }
  @media (max-width: 760px) { .album { grid-template-columns: minmax(0, 1fr); } .album .obal { max-width: 220px; } }
</style>
