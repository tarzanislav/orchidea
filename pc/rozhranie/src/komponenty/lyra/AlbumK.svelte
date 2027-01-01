<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  /** Album: klik otvorí skladby, kruh ho prehrá, pravé tlačidlo ukáže ostatné. Rovnaký v klikacom návrhu aj v programe. */
  let { nazov, pod, hra = false, bezi = false, obraz, otvor, hraj, ponuka, id }: { nazov: string; pod: string; /** je v prehrávači */ hra?: boolean; bezi?: boolean; /** bez neho je tam ikona */ obraz?: Snippet; otvor: () => void; hraj: () => void; ponuka: (e: MouseEvent) => void; id?: string } = $props()
</script>

<div class="karta"><button class="otv" {id} onclick={otvor} oncontextmenu={ponuka}><span class="obal">{#if obraz}{@render obraz()}{:else}<i><Ikona meno="album" v={44} /></i>{/if}</span><b class="jeden" class:hra>{nazov}</b><small class="jeden">{pod || '\u00a0'}</small></button>
  <button class="hr" onclick={hraj} aria-label={`${hra && bezi ? 'Pozastaviť' : 'Prehrať'} ${nazov}`}><Ikona meno={hra && bezi ? 'pauza' : 'hrat'} v={22} /></button></div>

<style>
  .karta { position: relative; } .otv { display: block; width: 100%; border-radius: 14px; }
  .obal > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; } .obal { position: relative; display: block; aspect-ratio: 1; margin-bottom: 10px; border-radius: 14px; overflow: hidden; background: var(--plocha-2); transition: box-shadow 0.2s; } .karta:hover .obal { box-shadow: var(--tien); } i { display: grid; place-items: center; height: 100%; color: var(--text-3); }
  .hr { position: absolute; right: 10px; top: 10px; display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--akcent); color: var(--na-akcente); opacity: 0; transition: opacity 0.15s; } .karta:hover .hr, .hr:focus-visible { opacity: 1; }
  b, small { display: block; } b { font-weight: 680; } b.hra { color: var(--akcent-text); } small { font-size: 13.5px; color: var(--text-2); }
</style>
