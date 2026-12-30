<script lang="ts">
  import type { Znacka } from './most'
  /** Kvet stavu: jeden lístok je jedna krabička, vypnutá a chýbajúca len obrysom. */
  let { stavy, v }: { stavy: Znacka[]; v?: number } = $props()
  const FARBA: Partial<Record<Znacka, string>> = { ok: 'var(--listok)', pracuje: 'var(--listok)', pozor: 'var(--l-pozor)', neozyva: 'var(--l-pozor)', zasah: 'var(--l-zle)' }
  const n = $derived(Math.max(stavy.length, 5))
  /* pri viac ako siedmich sú lístky užšie, aby sa neprekrývali */
  const listok = $derived.by(() => { const [a, b] = n > 9 ? [10, 9] : n > 6 ? [15, 14] : [20, 18]; return `M0 -6C-${a} -14 -${b} -44 0 -46C${b} -44 ${a} -14 0 -6Z` })
</script>

<svg class="kvet" width={v} height={v} viewBox="-50 -50 100 100" aria-hidden="true">
  {#each { length: n }, i (i)}
    {@const f = stavy[i] && FARBA[stavy[i]]}
    <path transform="rotate({(360 / n) * i})" d={listok} fill={f ?? 'none'} stroke={f ? 'var(--akcent-text)' : 'var(--ciara-2)'} stroke-width="1.3" stroke-dasharray={f ? undefined : '3 3'} />
  {/each}
  <circle r="8.5" fill="var(--akcent)" /><circle r="3.4" fill="var(--zlata)" />
</svg>
