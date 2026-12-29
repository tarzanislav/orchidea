<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from './Ikona.svelte'
  /** Film alebo seriál v mriežke. `obraz` je kresba alebo plagát; bez neho je na farebnej karte názov. */
  let { nazov, pod, obraz, sNazvom = false, znacka = '', chcem = false, pozrete = false, priebeh = null, sirka, prelet = false, id, otvor }: {
    nazov: string; pod: string; obraz?: Snippet; /** názov aj cez obrázok (nakreslený plagát ho sám nemá) */ sNazvom?: boolean; znacka?: string; chcem?: boolean; pozrete?: boolean; priebeh?: number | null; sirka?: number; prelet?: boolean; id?: string; otvor: () => void
  } = $props()
</script>

<button class="karta" {id} style:width={sirka ? `${sirka}px` : null} onclick={otvor} title={nazov}>
  <span class="plagat" class:bez={!obraz} style:view-transition-name={prelet ? 'plagat' : null}>
    {@render obraz?.()}
    {#if sNazvom || !obraz}<span class="meno">{nazov}</span>{/if}
    {#if znacka}<span class="znacka">{znacka}</span>{/if}
    {#if chcem || pozrete}<span class="rohy">{#if chcem}<i title="Chcem vidieť"><Ikona meno="zalozkaplna" v={16} /></i>{/if}{#if pozrete}<i title="Pozreté"><Ikona meno="fajka" v={15} /></i>{/if}</span>{/if}
    {#if priebeh}<span class="priebeh"><i style:width={`${priebeh * 100}%`}></i></span>{/if}
  </span>
  <span class="nazov jeden">{nazov}</span>
  <span class="male tlmene jeden">{pod || '\u00a0'}</span>
</button>

<style>
  .karta { display: flex; flex-direction: column; width: 100%; border-radius: var(--r-stred); }
  .plagat { position: relative; aspect-ratio: 2 / 3; border-radius: var(--r-stred); overflow: hidden; margin-bottom: 9px; transition: transform 0.25s var(--plynule), box-shadow 0.25s; }
  .plagat > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; }
  .karta:hover .plagat { transform: translateY(-4px); box-shadow: var(--tien); }
  .meno {
    position: absolute; inset: auto 0 0; padding: 46px 14px 16px; color: #fff; text-align: center;
    font: 850 19px/1.08 var(--pismo-titul); letter-spacing: -0.01em; text-wrap: balance; overflow-wrap: anywhere;
    background: linear-gradient(transparent, rgb(5 10 22 / 0.78) 62%);
  }
  .bez { display: grid; align-items: center; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); } .bez .meno { position: static; padding: 14px; background: none; }
  .nazov { font-weight: 600; }
  .znacka { position: absolute; top: 9px; left: 9px; padding: 2px 9px; border-radius: 9px; background: #fff; color: #1a1430; font-size: 13px; font-weight: 700; }
  .rohy { position: absolute; top: 9px; right: 9px; display: grid; gap: 5px; } .rohy i { display: grid; place-items: center; width: 27px; height: 27px; border-radius: 50%; background: rgb(8 12 26 / 0.72); color: #fff; }
  .priebeh { position: absolute; inset: auto 12px 9px; height: 4px; border-radius: 2px; background: rgb(255 255 255 / 0.32); overflow: hidden; }
  .priebeh i { display: block; height: 100%; background: var(--akcent-nad); border-radius: 2px; }
</style>
