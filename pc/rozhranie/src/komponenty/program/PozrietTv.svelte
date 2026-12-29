<script lang="ts" module>
  import type { MenoIkony } from '../Ikona.svelte'
  import type { StanicaTv } from './tv'
  export interface PolozkaPozriet {
    id: string; s: StanicaTv; nazov: string; /** stanica, čas a dĺžka */ riadok: string; prehraj?: () => void; /** kým sa nedá prehrať: prečo alebo kedy */ poznamka?: { ikona: MenoIkony; text: string }
    /** `neda` = prečo sa nedá stiahnuť; `je` = už je v Na stiahnutie */ stiahnut: { urob: () => void; neda?: string; je?: boolean }; odober: () => void
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  /** Na zhliadnutie: relácie vybrané v TV programe. Rovnaké v klikacom návrhu aj v programe. */
  let { skupiny, pridaj, veta, obraz, prazdne }: { skupiny: { nadpis: string; polozky: PolozkaPozriet[] }[]; pridaj: () => void; veta?: string; obraz: Snippet<[PolozkaPozriet]>; prazdne: Snippet } = $props()
  const pocet = $derived(skupiny.reduce((a, x) => a + x.polozky.length, 0))
</script>

<div class="stranka">
  <div class="hlava" class:s-vetou={!!veta}><h1>Na zhliadnutie</h1><span class="tlmene cisla">{pocet || ''}</span><span class="volno"></span>{#if pocet}<button class="tl" onclick={pridaj}><Ikona meno="program" v={18} />Pridať z TV programu</button>{/if}</div>
  {#if !pocet}{@render prazdne()}{:else if veta}<p class="tlmene veta">{veta}</p>{/if}
  {#each skupiny as g (g.nadpis)}{#if g.polozky.length}
    <section><h2>{g.nadpis}</h2><ul>
      {#each g.polozky as p (p.id)}
        <li><span class="ob">{@render obraz(p)}</span><span class="t"><b>{p.nazov}</b><small class="cisla">{p.riadok}</small></span>
          {#if p.prehraj}<button class="tl hlavne" onclick={p.prehraj}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{:else if p.poznamka}<span class="poznamka cisla"><Ikona meno={p.poznamka.ikona} v={17} />{p.poznamka.text}</span>{/if}
          <button class="tl ikona" onclick={p.stiahnut.urob} aria-pressed={p.stiahnut.je} aria-label={`${S.stiahnut} ${p.nazov}`} title={p.stiahnut.neda ?? (p.stiahnut.je ? 'Odobrať z Na stiahnutie' : S.stiahnut)} disabled={!!p.stiahnut.neda}><Ikona meno={p.stiahnut.je ? 'fajka' : 'stiahnut'} v={18} /></button>
          <button class="tl tiche ikona" onclick={p.odober} aria-label={`Odobrať ${p.nazov}`} title="Odobrať"><Ikona meno="x" v={18} /></button></li>
      {/each}
    </ul></section>{/if}{/each}
</div>

<style>
  .hlava { margin-bottom: 20px; } .s-vetou { margin-bottom: 6px; } .veta { margin-bottom: 20px; }
  section + section { margin-top: 30px; } h2 { margin-bottom: 12px; } li { display: flex; align-items: center; gap: 10px; padding: 10px 14px 10px 10px; border-radius: 14px; background: var(--plocha); } li + li { margin-top: 6px; }
  .ob { position: relative; flex: none; width: 116px; aspect-ratio: 16 / 9; border-radius: 10px; overflow: hidden; } .t { flex: 1; min-width: 0; padding: 0 8px; } b, small { display: block; } b { font-weight: 700; font-size: 16px; overflow-wrap: anywhere; } small { font-size: 13.5px; color: var(--text-2); }
  .poznamka { display: flex; align-items: center; gap: 8px; color: var(--text-2); font-size: 14px; } .tl:disabled { opacity: 0.4; cursor: default; }
  @media (max-width: 760px) { li { flex-wrap: wrap; } }
</style>
