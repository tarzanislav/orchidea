<script lang="ts">
  /** Panel Zvuk pri hudbe: čo sa so zvukom deje a čo sa o ňom vie. */
  let { prepinace, riadky }: { prepinace: { id: string; nazov: string; opis: string; je: boolean; zmen: (ano: boolean) => void }[]; riadky: [string, string][] } = $props()
</script>

<section>{#each prepinace as x (x.id)}<label class="zap"><span>{x.nazov}<small>{x.opis}</small></span><input type="checkbox" role="switch" id={`zvuk-${x.id}`} checked={x.je} onchange={(e) => x.zmen(e.currentTarget.checked)} /></label>{/each}</section>
{#if riadky.length}<section class="ciara">{#each riadky as [k, t] (k)}<div class="krok"><span>{k}</span><span class:cisla={t.endsWith('Hz')}>{t}</span></div>{/each}</section>{/if}

<style>
  .zap input { appearance: none; flex: none; width: 42px; height: 25px; margin: 0; border-radius: 13px; background: rgb(255 255 255 / 0.34); cursor: pointer; } .zap input::before { content: ''; display: block; width: 19px; height: 19px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .zap input:checked { background: var(--akcent-nad); } .zap input:checked::before { transform: translateX(17px); }
  .zap { display: flex; align-items: center; gap: 14px; min-height: 58px; padding: 6px 10px; border-radius: 10px; font-weight: 600; cursor: pointer; } .zap:hover { background: var(--plocha-2); } .zap > span { flex: 1; } .zap small { display: block; font-size: 13.5px; font-weight: 500; color: var(--text-2); }
  .ciara { margin-top: 16px; padding-top: 10px; border-top: 1px solid rgb(255 255 255 / 0.16); } .krok { display: flex; align-items: center; justify-content: space-between; min-height: 48px; padding: 0 0 0 10px; font-weight: 550; }
</style>
