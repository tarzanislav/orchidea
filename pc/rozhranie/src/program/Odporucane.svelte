<script lang="ts">
  /* Odporúčania z Večernice nad TV programom. Klik ukáže podrobnosti, sťahovať sa začne až na príkaz. */
  import Ikona from '../komponenty/Ikona.svelte'
  import type { Odporucana, Zostava } from './most'
  import { app, hodiny, menoDna, vNoci } from './stav.svelte'

  let { otvor, skry }: { otvor: (o: Odporucana) => void; skry: () => void } = $props()
  const NAZVY: Record<Zostava['id'], string> = { plagaty: 'Dnes večer', jedalnicek: 'Jedálniček', tyzden: 'Tento týždeň' }
  const DOVODY: Record<string, string> = { chcem: 'Chcem vidieť', pripnute: 'Vybrané vo Večernici', hodnotenie: 'Vysoko hodnotené', premiera: 'Premiéra', nazivo: 'Naživo', prehlad: 'Prehľad správ' }
  const CHODY: Record<string, string> = { ranajky: 'Raňajky', dopoludnie: 'Desiata', obed: 'Obed', popoludnie: 'Olovrant', vecera: 'Večera', hlavny: 'Hlavný chod', dezert: 'Dezert' }
  let vybrana = $state<Zostava['id'] | null>(null)
  const zostava = $derived(app.odporucania.find((z) => z.id === vybrana) ?? app.odporucania[0])
  const popis = (o: Odporucana) => [o.chod && CHODY[o.chod], o.preco && DOVODY[o.preco]].filter(Boolean).join(' · ')
</script>

{#if zostava}
  <section class="odporucane" aria-label="Odporúčané z Večernice">
    <div class="uvod"><h2>Odporúčané</h2>
      {#if app.odporucania.length > 1}<label><select aria-label="Druh odporúčaní" value={zostava.id} onchange={(e) => (vybrana = e.currentTarget.value as Zostava['id'])}>{#each app.odporucania as z (z.id)}<option value={z.id}>{NAZVY[z.id]}</option>{/each}</select><Ikona meno="dole" v={14} /></label>
      {:else}<small>{NAZVY[zostava.id]}</small>{/if}</div>
    <div class="karty">
      {#each zostava.relacie as o (`${o.relacia.od} ${o.stanica} ${o.relacia.nazov}`)}
        <button class="karticka" class:videne={o.relacia.pozrete && app.stav?.stlmit_pozrete} onclick={() => otvor(o)}>
          <small class="cisla jeden">{o.den ? `${menoDna(o.den)} ` : ''}{vNoci(o.relacia.od)}{hodiny(o.relacia.od)}{o.stanica ? ` · ${o.stanica}` : ''}</small>
          <b class="dva">{o.relacia.nazov}</b>
          {#if popis(o)}<em class="jeden">{popis(o)}</em>{/if}
        </button>
      {/each}
    </div>
    <button class="tl ikona" onclick={skry} aria-label="Skryť odporúčané" title="Skryť odporúčané"><Ikona meno="x" v={16} /></button>
  </section>
{/if}

<style>
  .odporucane { display: flex; align-items: center; gap: 14px; padding: 10px 10px 10px 16px; border-radius: 14px; background: var(--panel); box-shadow: 0 0 0 1px var(--ciara); }
  .uvod { flex: none; width: 128px; } h2 { font-size: 16px; } .uvod small { color: var(--text-2); font-size: 13.5px; } .uvod label { position: relative; display: flex; align-items: center; margin-top: 4px; } .uvod label :global(svg) { position: absolute; right: 9px; pointer-events: none; } .uvod select { width: 100%; height: 32px; padding: 0 26px 0 10px; font-size: 13.5px; }
  .karty { flex: 1; display: flex; gap: 8px; min-width: 0; padding: 2px; overflow-x: auto; scrollbar-width: thin; }
  .karticka { flex: 1 0 168px; max-width: 280px; min-height: 76px; padding: 8px 12px 9px; border-radius: 11px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); transition: background-color 0.12s; }
  .karticka:hover { background: color-mix(in oklab, var(--plocha), var(--akcent) 14%); } .karticka small { display: block; font-size: 13px; color: var(--text-2); }
  .karticka b { display: -webkit-box; font-weight: 700; font-size: 15px; line-height: 1.28; } .dva { -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  em { display: block; margin-top: 2px; font-style: normal; font-weight: 700; font-size: 13px; color: var(--akcent-text); }
  .videne { opacity: 0.55; } .ikona { flex: none; align-self: flex-start; width: 30px; height: 30px; }
</style>
