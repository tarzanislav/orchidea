<script lang="ts">
  /** Pohyb v rytme za obalom. Bez `hodnot` je len naznačený; program doň posiela skutočný zvuk, 0 až 255 na stĺpec. */
  let { stoji, hodnoty }: { stoji: boolean; hodnoty?: number[] | null } = $props()
  const zive = $derived(hodnoty !== undefined)
</script>

<div class="viz" class:stojiV={stoji} class:zive aria-hidden="true">{#each Array.from({ length: zive ? 48 : 56 }, (_, i) => i) as i (i)}<i style:--v={0.25 + ((i * 37) % 70) / 100} style:animation-delay={zive ? null : `${-((i * 53) % 90) / 60}s`} style:transform={zive ? `scaleY(${Math.max(0.02, (hodnoty?.[i] ?? 0) / 255)})` : null}></i>{/each}</div>

<style>
  .viz { position: absolute; inset: auto 0 150px; display: flex; align-items: flex-end; justify-content: center; gap: 7px; height: 34vh; padding: 0 5vw; } :global(.s-panelom) .viz { right: 384px; } .viz i { flex: 1; max-width: 16px; height: 100%; border-radius: 6px 6px 0 0; background: linear-gradient(color-mix(in oklab, var(--ton), #fff 45%), transparent); opacity: 0.5; transform-origin: bottom; transform: scaleY(0.06); animation: skac 0.62s ease-in-out infinite alternate; } .stojiV i { animation-play-state: paused; } @keyframes skac { to { transform: scaleY(var(--v)); } }
  :global([data-pohyb='nie']) .viz i { animation: none; transform: scaleY(calc(var(--v) * 0.5)); }
  .zive i { animation: none; transition: transform 0.07s linear; }
</style>
