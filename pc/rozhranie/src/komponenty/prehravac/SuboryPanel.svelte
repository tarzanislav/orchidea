<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Videá otvoreného priečinka v poradí, v akom sa prehrajú. */
  let { subory, je, vyber, nahodne, prepniNahodne }: { subory: { id: string; nazov: string; udaj?: string }[]; /** ktorý hrá */ je?: string; vyber: (id: string) => void; nahodne: boolean; prepniNahodne: () => void } = $props()
  const zameraj = (n: HTMLElement, ano: boolean) => { if (ano) n.scrollIntoView({ block: 'nearest' }) }
</script>

<label class="nahodne"><Ikona meno="nahodne" v={19} /><span>Náhodné poradie</span><input type="checkbox" role="switch" class="prepinac" checked={nahodne} onchange={prepniNahodne} /></label>
{#each subory as s, i (s.id)}<button class="polozka" class:je={s.id === je} aria-current={s.id === je ? 'true' : undefined} use:zameraj={s.id === je} onclick={() => vyber(s.id)} title={s.nazov}><span class="cislo cisla">{#if s.id === je}<Ikona meno="hrat" v={17} />{:else}{i + 1}{/if}</span><b>{s.nazov}</b>{#if s.udaj}<small class="cisla">{s.udaj}</small>{/if}</button>{/each}

<style>
  .nahodne { display: flex; align-items: center; gap: 12px; min-height: 48px; margin-bottom: 8px; padding: 0 10px 8px; border-bottom: 1px solid rgb(255 255 255 / 0.16); font-weight: 600; cursor: pointer; } .nahodne span { flex: 1; }
  .polozka { display: grid; grid-template-columns: 28px minmax(0, 1fr) auto; gap: 10px; align-items: center; width: 100%; min-height: 48px; padding: 7px 12px 7px 8px; border-radius: 11px; } .polozka:hover { background: var(--plocha-2); } .polozka.je { background: rgb(255 255 255 / 0.2); }
  .cislo { display: grid; place-items: center; color: var(--text-2); font-size: 14px; } b { font-weight: 600; line-height: 1.25; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; } .je b { font-weight: 720; } small { font-size: 13.5px; color: var(--text-2); }
</style>
