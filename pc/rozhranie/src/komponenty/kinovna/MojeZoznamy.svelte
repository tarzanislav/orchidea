<script module lang="ts">
  export interface ZoznamKarty { id: string; nazov: string; pod: string; /** koľko obrázkov je na kope, najviac 3 */ obrazkov: number }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  /** Vlastné zoznamy: kopa prvých plagátov, názov a počet. */
  let { zoznamy, otvor, vytvor, obraz, stav }: { zoznamy: ZoznamKarty[]; otvor: (id: string) => void; vytvor: (nazov: string) => void; obraz: Snippet<[string, number]>; /** načítava sa, neprišlo alebo žiadny nie je */ stav?: Snippet } = $props()
  let nove = $state<string | null>(null)
  const zameraj = (n: HTMLInputElement) => n.focus()
  function hotovo(e: SubmitEvent) { e.preventDefault(); const n = nove?.trim(); if (n) vytvor(n); nove = null }
</script>

<div class="hlava"><h1>Moje zoznamy</h1><span class="volno"></span>
  {#if nove === null}<button class="tl hlavne" onclick={() => (nove = '')}><Ikona meno="plus" v={18} />Nový zoznam</button>
  {:else}<form onsubmit={hotovo}><label class="pole"><input id="novy-zoznam" use:zameraj bind:value={nove} placeholder="Názov zoznamu" aria-label="Názov zoznamu" /></label><button class="tl hlavne">Vytvoriť</button><button type="button" class="tl tiche" onclick={() => (nove = null)}>Zrušiť</button></form>{/if}</div>
{@render stav?.()}
<div class="zoznamy">
  {#each zoznamy as z (z.id)}
    <button onclick={() => otvor(z.id)}><span class="kopa">{#each Array.from({ length: Math.min(3, z.obrazkov) }, (_, i) => i) as i (i)}<span style:--i={i}>{@render obraz(z.id, i)}</span>{:else}<em><Ikona meno="zoznam" v={30} /></em>{/each}</span><b class="jeden">{z.nazov}</b><small>{z.pod}</small></button>
  {/each}
</div>

<style>
  form { display: flex; gap: 8px; flex-wrap: wrap; }
  .zoznamy { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 22px 18px; } .zoznamy button { padding: 12px 12px 14px; border-radius: 18px; } .zoznamy button:hover { background: var(--plocha); }
  .kopa { position: relative; display: block; height: 190px; margin-bottom: 14px; border-radius: 14px; background: var(--plocha-2); overflow: hidden; } .kopa > span { position: absolute; top: 20px; left: calc(50% - 52px + (var(--i) - 1) * 46px); width: 104px; aspect-ratio: 2 / 3; border-radius: 10px; box-shadow: var(--tien); transform: rotate(calc((var(--i) - 1) * 5deg)); transition: transform 0.25s var(--plynule); } .zoznamy button:hover .kopa > span { transform: translateY(-6px) rotate(calc((var(--i) - 1) * 7deg)); }
  .kopa :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; border-radius: 10px; }
  em { display: grid; place-items: center; height: 100%; color: var(--text-3); } b, small { display: block; } b { font: 750 17px/1.3 var(--pismo-titul); } small { font-size: 13.5px; color: var(--text-3); }
</style>
