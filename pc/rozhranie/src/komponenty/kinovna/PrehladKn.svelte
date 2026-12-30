<script module lang="ts">
  export interface KartaPrehladu { id: string; nazov: string; pod: string; podiel?: number }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { Riadok } from '../../lib/stav.svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  import Usporiadat from '../Usporiadat.svelte'
  /** Úvodná stránka Kinovny. Ktoré riadky a v akom poradí, si človek zvolí; prázdny riadok sa neukáže. */
  let { riadky, usporiadaj, pokracovat, dalsie, rady, tematicke, obraz, hraj, titul, stav }: {
    riadky: Riadok[]; usporiadaj: (r: Riadok[]) => void
    pokracovat: KartaPrehladu[]; /** ďalšie diely rozpozeraných seriálov */ dalsie: KartaPrehladu[]
    /** Novo pridané filmy a seriály, Chcem vidieť */ rady: Record<string, { pocet: number; vsetko: () => void } | undefined>; tematicke?: Snippet
    /** obrázok karty v riadkoch Pokračovať a Ďalšie diely */ obraz: Snippet<['pokracovat' | 'dalsie', number]>; hraj: (kde: 'pokracovat' | 'dalsie', i: number) => void; titul: Snippet<[string, number]>
    /** kým sa knižnica načítava alebo keď sa to nepodarilo */ stav?: Snippet
  } = $props()
</script>

<div class="stranka">
  <div class="hlava"><h1>Kinovna</h1><span class="volno"></span><Usporiadat {riadky} zmen={usporiadaj} /></div>
  {@render stav?.()}
  {#each riadky.filter((r) => r.vidno) as r (r.id)}
    {#if r.id === 'pokracovat'}{#if pokracovat.length}
      <section><h2>{r.nazov}</h2><div class="siroke">
        {#each pokracovat as t, i (t.id)}
          <button onclick={() => hraj('pokracovat', i)}>{@render obraz('pokracovat', i)}<span class="hr"><Ikona meno="hrat" v={20} /></span><span class="popis"><b class="jeden">{t.nazov}</b><small class="jeden">{t.pod}</small></span><span class="priebeh"><i style:width={`${(t.podiel ?? 0) * 100}%`}></i></span></button>
        {/each}
      </div></section>{/if}
    {:else if r.id === 'dalsie'}{#if dalsie.length}
      <section><h2>{r.nazov}</h2><div class="rad">{#each dalsie as t, i (t.id)}<button class="diel" onclick={() => hraj('dalsie', i)}><span class="ob">{@render obraz('dalsie', i)}<span class="hr"><Ikona meno="hrat" v={20} /></span></span><b class="jeden">{t.nazov}</b><small class="jeden">{t.pod}</small></button>{/each}</div></section>{/if}
    {:else if r.id === 'tematicke'}{#if tematicke}
      <section><h2>{r.nazov}</h2><div class="temy">{@render tematicke()}</div></section>{/if}
    {:else if rady[r.id]?.pocet}{@const z = rady[r.id]!}
      <section><div class="nadpis"><h2>{r.nazov}</h2><button class="tl tiche" onclick={z.vsetko} aria-label={`Zobraziť všetko: ${r.nazov}`}>{S.vsetko}</button></div><div class="rad">{#each Array.from({ length: z.pocet }, (_, i) => i) as i (i)}{@render titul(r.id, i)}{/each}</div></section>
    {/if}
  {/each}
</div>

<style>
  .hlava { margin-bottom: 8px; }
  .diel { width: 250px; } .ob { position: relative; display: block; aspect-ratio: 16 / 9; margin-bottom: 9px; border-radius: var(--r-stred); overflow: hidden; background: var(--plocha-2); } .diel b { font: 680 15px/1.35 var(--pismo); } .diel small { color: var(--text-3); }
  section + section { margin-top: 32px; } h2 { margin-bottom: 12px; }
  .nadpis { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; } .nadpis h2 { margin: 0; }
  .siroke { display: grid; grid-template-columns: repeat(auto-fit, minmax(230px, 1fr)); gap: 14px; }
  .siroke button { position: relative; aspect-ratio: 16 / 9; max-height: 230px; width: 100%; border-radius: var(--r-velky); overflow: hidden; color: #fff; background: var(--plocha-2); }
  .popis { position: absolute; inset: auto 0 0; padding: 48px 18px 17px; background: linear-gradient(transparent, rgb(6 12 28 / 0.84)); }
  b, small { display: block; } b { font: 780 19px/1.2 var(--pismo-titul); } small { font-size: 13.5px; color: rgb(255 255 255 / 0.86); }
  .hr { position: absolute; right: 14px; top: 14px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } button:hover .hr, button:focus-visible .hr { opacity: 1; }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.25); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  .siroke :global(img), .ob :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
