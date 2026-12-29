<script lang="ts">
  /** Herci a tvorcovia; údaj, ktorý zdroj nemá, sa vynechá. */
  let { herci, ludia }: { herci: { meno: string; postava?: string }[]; ludia: [string, string][] } = $props()
</script>

<section>
  <h2>Herci a tvorcovia</h2>
  {#if herci.length}<div class="rad">{#each herci as h, i (i)}<div class="osoba"><span style:background={`oklch(52% 0.09 ${(h.meno.length * 47 + (h.meno.codePointAt(0) ?? 0) * 13) % 360})`}>{h.meno.split(' ').filter(Boolean).map((x) => x[0]).slice(0, 3).join('')}</span><b>{h.meno}</b>{#if h.postava}<small>{h.postava}</small>{/if}</div>{/each}</div>{/if}
  {#if ludia.length}<dl>{#each ludia as [a, b] (a)}<div><dt>{a}</dt><dd>{b}</dd></div>{/each}</dl>{/if}
</section>

<style>
  .osoba { width: 118px; text-align: center; font-size: 14px; } .osoba span { display: grid; place-items: center; width: 84px; height: 84px; margin: 0 auto 9px; border-radius: 50%; color: #fff; font: 780 26px var(--pismo-titul); } .osoba b { line-height: 1.25; }
  dl { display: flex; flex-wrap: wrap; gap: 8px 38px; margin-top: 14px; } dt { font-size: 13px; color: var(--text-3); } dd { font-weight: 600; }
  h2 { margin-bottom: 14px; } b, small { display: block; } b { font-weight: 680; } small { font-size: 13px; color: var(--text-3); }
</style>
