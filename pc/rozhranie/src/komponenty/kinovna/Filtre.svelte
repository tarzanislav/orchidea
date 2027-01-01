<script module lang="ts">
  export type KtoryFilter = 'druh' | 'zaner' | 'kvalita' | 'krajina' | 'zvuk' | 'titulky' | 'jazyk'
  export type HodnotyFiltrov = Record<KtoryFilter, string[]>
  export const ZIADNE = (): HodnotyFiltrov => ({ druh: [], zaner: [], kvalita: [], krajina: [], zvuk: [], titulky: [], jazyk: [] })
</script>

<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import Vyber, { type Moznost } from '../Vyber.svelte'
  /** Pás filtrov nad knižnicou: v jednom filtri platí „alebo“, medzi filtrami „a zároveň“. Výber sa dá uložiť pod menom. */
  let { f, moznosti, zmen, ulozene, uloz, pocet }: {
    f: HodnotyFiltrov; /** filter bez možností sa neukáže */ moznosti: Partial<Record<KtoryFilter, (string | Moznost)[]>>; zmen: (f: HodnotyFiltrov) => void
    /** Moje filtre */ ulozene: [string, Partial<HodnotyFiltrov>][]; uloz: (meno: string, f: HodnotyFiltrov) => void
    /** náhodný výber: koľko návrhov, a dá sa vybrať aj druh */ pocet?: { n: number; zmen: (n: number) => void }
  } = $props()
  const NAZVY: [KtoryFilter, string][] = [['zaner', 'Žáner'], ['kvalita', 'Kvalita'], ['krajina', 'Krajina pôvodu'], ['zvuk', 'Jazyk zvuku'], ['titulky', 'Jazyk titulkov'], ['jazyk', 'Jazyk originálu']]
  let vybrane = $state(''), meno = $state<string | null>(null)
  const zvolene = $derived(Object.values(f).some((x) => x.length))
  /* Vyčistenie zvonka (Zobraziť všetko) zruší aj vybrané Moje filtre. */
  $effect(() => { if (!zvolene) vybrane = '' })
  const jeden = (k: KtoryFilter) => (v: string[]) => { vybrane = ''; zmen({ ...f, [k]: v }) }
  function pouzi(n: string) { zmen({ ...ZIADNE(), ...ulozene.find((s) => s[0] === n)?.[1] }); vybrane = n }
  function hotovo(e: SubmitEvent) { e.preventDefault(); const n = meno?.trim(); if (n) { uloz(n, f); vybrane = n } meno = null }
  const zameraj = (n: HTMLInputElement) => n.focus()
</script>

<div class="filtre">
  {#if pocet}<Vyber nazov="Druh" viac moznosti={moznosti.druh ?? []} vybrane={f.druh} zmen={jeden('druh')} />{/if}
  {#each NAZVY as [k, n] (k)}{#if (moznosti[k]?.length ?? 0) > 1 || f[k].length}<Vyber nazov={n} viac moznosti={moznosti[k] ?? f[k]} vybrane={f[k]} zmen={jeden(k)} />{/if}{/each}
  {#if zvolene}<button class="tl tiche" onclick={() => zmen(ZIADNE())}><Ikona meno="x" v={16} />Vymazať filtre</button>{/if}
  <span class="volno"></span>
  {#if pocet}<div class="krok" role="group" aria-label="Počet návrhov"><button onclick={() => pocet.zmen(Math.max(1, pocet.n - 1))} aria-label="Menej">−</button><output class="cisla">{pocet.n} návrhov</output><button onclick={() => pocet.zmen(Math.min(20, pocet.n + 1))} aria-label="Viac">+</button></div>{/if}
  {#if meno !== null}<form onsubmit={hotovo}><label class="pole"><input id="meno-filtrov" use:zameraj bind:value={meno} placeholder="Názov, napríklad Nedeľa" aria-label="Názov uložených filtrov" /></label><button class="tl hlavne">Uložiť filtre</button></form>
  {:else}{#if zvolene && !vybrane}<button class="tl tiche" onclick={() => (meno = '')}><Ikona meno="plus" v={16} />Uložiť filtre</button>{/if}
    {#if ulozene.length}<Vyber nazov="Moje filtre" vpravo moznosti={ulozene.map((s) => s[0])} vybrane={vybrane ? [vybrane] : []} zmen={(v) => pouzi(v[0]!)} />{/if}{/if}
</div>

<style>
  .filtre { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 22px; } .filtre .volno { flex: 1; } form { display: flex; gap: 8px; } form .pole { width: 230px; }
  .krok { display: flex; align-items: center; border-radius: 11px; background: var(--plocha-2); } .krok button { width: 38px; height: 38px; font-size: 19px; font-weight: 600; text-align: center; border-radius: 11px; } .krok button:hover { background: color-mix(in oklab, var(--plocha-2), var(--text) 10%); } .krok output { min-width: 86px; text-align: center; font-weight: 600; font-size: 14px; }
</style>
