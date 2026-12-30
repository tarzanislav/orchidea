<script lang="ts">
  import { CIEL, STROP, hodnota, rozvrhni, sk, type Moznosti } from './graf'
  /** Graf s bublinou: hodnoty všetkých krabičiek na mieste ukazovateľa alebo po šípkach na klávesnici. */
  let { o, trieda = '' }: { o: Moznosti; trieda?: 'maly' | 'pas3' | 'iskra' | '' } = $props()
  let W = $state(0), H = $state(0), sirkaBubliny = $state(0), el: HTMLElement | undefined = $state()
  /** poradie vybraného miesta na osi x */
  let kde = $state<number | null>(null)
  let poz = $state(-1)
  const g = $derived(W && H ? rozvrhni(o, W, H) : null)
  const tu = $derived.by(() => {
    if (!g || kde == null || g.xs[kde] == null) return null
    const x = g.xs[kde], hodnoty = o.rady.map((r) => ({ r, v: hodnota(r, x, g.tolerancia) })).filter((h): h is { r: typeof h.r; v: number } => h.v != null && !(o.stlpce && !h.v)).sort((a, b) => b.v - a.v)
    const nadpis = o.x ? (o.xNazov ?? o.x)[x] : o.xText ? o.xText(x) : sk(x), px = g.X(x), vlavo = px + 14 + sirkaBubliny > W ? px - 14 - sirkaBubliny : px + 14
    return { px, nadpis, hodnoty, vlavo: (el?.offsetLeft ?? 0) + Math.max(0, vlavo), hore: (el?.offsetTop ?? 0) + g.T + 4, znacka: o.znacky?.[x] }
  })
  const najblizsie = (px: number) => { if (g) kde = g.xs.reduce((n, v, i) => (Math.abs(g.X(v) - px) < Math.abs(g.X(g.xs[n]) - px) ? i : n), 0) }
  function klaves(e: KeyboardEvent) {
    if (!g) return
    if (e.key === 'Escape') { kde = null; return }
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
    poz = Math.max(0, Math.min(g.xs.length - 1, (poz < 0 ? g.xs.length - 1 : poz) + (e.key === 'ArrowLeft' ? -1 : 1)))
    kde = poz
    e.preventDefault()
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions – hodnoty sa dajú prejsť šípkami -->
<div class="graf {trieda}" bind:this={el} bind:clientWidth={W} bind:clientHeight={H} role="img" tabindex="0" aria-label="{o.popis}. Šípkami vľavo a vpravo prechádzaš hodnoty."
  onmousemove={(e) => najblizsie(e.clientX - e.currentTarget.getBoundingClientRect().left)} onmouseleave={() => (kde = null)} onblur={() => (kde = null)} onkeydown={klaves}
  onfocus={(e) => { if (e.currentTarget.matches(':focus-visible') && g) kde = poz < 0 ? g.xs.length - 1 : poz }}>
  {#if g}
    <svg width={W} height={H} aria-hidden="true">
      {#each g.ciary as c, i (i)}<line class="os" class:zaklad={c.zaklad} x1={g.L} x2={g.P} y1={c.y} y2={c.y} />{/each}
      {#each g.napisy as n, i (i)}<text x={n.x} y={n.y} text-anchor={n.kotva}>{n.text}</text>{/each}
      {#if g.strop}<rect class="nad-stropom" x={g.L} y={g.strop.y} width={g.pw} height={g.strop.h} /><line class="ciel" x1={g.L} x2={g.P} y1={g.Y(CIEL)} y2={g.Y(CIEL)} /><line class="strop" x1={g.L} x2={g.P} y1={g.Y(STROP)} y2={g.Y(STROP)} />{/if}
      {#if o.ref}<line class="ciel" x1={g.L} x2={g.P} y1={g.Y(o.ref[0])} y2={g.Y(o.ref[0])} />{/if}
      {#each g.stlpce as s, i (i)}<path fill={s.farba} d={s.d} />{/each}
      {#each g.znacky as z, i (i)}<path fill="var(--text)" d="M{z.x} {z.y - 16}l5 5-5 5-5-5z" />{#if z.n > 1}<text class="silny" x={z.x + 9} y={z.y - 7}>{z.n}</text>{/if}{/each}
      {#each g.krivky as k, i (i)}<g class="krivka"><path d={k.d} stroke={k.farba} />{#each k.kruhy as b, j (j)}<circle cx={b.x} cy={b.y} r="4" fill={k.farba} />{/each}</g>{/each}
      {#each g.hrany as n, i (i)}<text class="hran" x={n.x} y={n.y}>{n.text}</text>{/each}
      {#each g.konce as n, i (i)}<text class="silny" x={n.x} y={n.y}>{n.text}</text>{/each}
      {#if tu && !o.stlpce}
        <line class="kriz" x1={tu.px} x2={tu.px} y1={g.T} y2={g.T + g.ph} />
        {#each tu.hodnoty as h (h.r.c)}<circle cx={tu.px} cy={g.Y(h.v)} r="5" fill={h.r.farba} stroke="var(--plocha)" stroke-width="2" />{/each}
      {/if}
    </svg>
  {/if}
</div>
{#if tu}
  <div class="bublina" role="status" bind:offsetWidth={sirkaBubliny} style:left="{tu.vlavo}px" style:top="{tu.hore}px">
    <b>{tu.nadpis}</b>
    {#each tu.hodnoty as h (h.r.c)}<div><i style:--f={h.r.farba}></i><span>{h.r.meno}</span><strong>{sk(h.v, o.des ?? 1)} {o.jedn}</strong></div>{:else}<div><span>bez údajov</span></div>{/each}
    {#if tu.znacka}<div><span>◆ aktualizácií</span><strong>{tu.znacka}</strong></div>{/if}
  </div>
{/if}
