<script lang="ts">
  import KartaZoznamu from '../komponenty/KartaZoznamu.svelte'
  import PrehladKn from '../komponenty/kinovna/PrehladKn.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import { app, chod, hrajDiel, hrajTitul, platneZoznamy, type Stranka } from '../lib/stav.svelte'
  import { diely, tituly, vZdroji, type Titul } from '../lib/udaje'
  const moje = tituly.filter((t) => vZdroji(t, 'Kinovna'))
  const rozpozerane = moje.filter((t) => t.priebeh)
  /** Seriály, pri ktorých je dopozeraný diel a čaká ďalší. */
  const dalsie = moje.filter((t) => t.druh === 'serial' && !t.priebeh).slice(0, 5).map((t, i) => ({ t, seria: 1, diel: 1 + i }))
  const tematicke = $derived(platneZoznamy())
  const RADY = $derived<Record<string, [Stranka, Titul[]]>>({
    filmy: ['filmy', moje.filter((t) => t.nove && t.druh === 'film')], serialy: ['serialy', moje.filter((t) => t.nove && t.druh === 'serial')], chcem: ['chcem', tituly.filter((t) => app.chcem.includes(t.id))],
  })
</script>

{#snippet obraz(kde: 'pokracovat' | 'dalsie', i: number)}{#if kde === 'pokracovat'}{@const t = rozpozerane[i]!}<Obraz scena={t.scena} paleta={t.paleta} />{:else}{@const x = dalsie[i]!}<Obraz scena={x.t.scena} paleta={x.t.paleta} semienko={x.diel + 5} />{/if}{/snippet}
{#snippet zoznamy()}{#each tematicke as z (z.id)}<KartaZoznamu {z} />{/each}{/snippet}
{#snippet titul(id: string, i: number)}<Plagat t={RADY[id]![1][i]!} sirka={168} />{/snippet}

<PrehladKn riadky={app.riadkyKinovne} usporiadaj={(r) => (app.riadkyKinovne = r)} {obraz} {titul} tematicke={tematicke.length ? zoznamy : undefined}
  pokracovat={rozpozerane.map((t) => ({ id: t.id, nazov: t.nazov, pod: `${t.diel ? `${t.diel}, ` : ''}zostáva ${t.zostava}`, podiel: t.priebeh }))} dalsie={dalsie.map(({ t, seria, diel }) => ({ id: t.id, nazov: t.nazov, pod: `${seria}. séria, ${diel + 1}. diel: ${diely[diel]![0]}` }))}
  rady={Object.fromEntries(Object.entries(RADY).map(([id, [kam, z]]) => [id, { pocet: z.length, vsetko: () => chod(kam) }]))} hraj={(kde, i) => { if (kde === 'pokracovat') hrajTitul(rozpozerane[i]!); else hrajDiel(dalsie[i]!.t, dalsie[i]!.seria, dalsie[i]!.diel) }} />
