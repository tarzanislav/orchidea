<script lang="ts">
  import { app, fronta, prepniNahodne, prepniOpakovat, pustZFronty } from '../lib/stav.svelte'
  import { novyZoznam, ponukaSkladby } from '../lib/lyra'
  import { minut, pocetSkladieb, skladba } from '../lib/udaje'
  import { trvanie } from '../lib/slovnik'
  import Rad from './lyra/Rad.svelte'
  import Obraz from './Obraz.svelte'
  import Prazdne from './Prazdne.svelte'
  /** Vymyslený rad skladieb klikacieho návrhu. */
  const ostava = $derived(minut(fronta.z.slice(fronta.i).map((x) => skladba(x.id))))
  function presun(k: number, na: number) {
    const hra = fronta.z[fronta.i]?.k, od = fronta.z.findIndex((x) => x.k === k)
    fronta.z.splice(na, 0, ...fronta.z.splice(od, 1))
    fronta.i = Math.max(0, fronta.z.findIndex((x) => x.k === hra))
  }
  function odober(k: number, i: number) { fronta.z.splice(i, 1); if (i < fronta.i) fronta.i-- }
</script>

{#snippet obal(i: number)}{@const a = skladba(fronta.z[i]!.id).album}<Obraz scena={a.scena} paleta={a.paleta} />{/snippet}
{#snippet prazdne()}<Prazdne ikona="zoznam" kresba="hudba-a-divadlo" nadpis="V rade nič nie je" text="Prehraj album alebo skladbu a ďalšie sa zaradia za ňu." />{/snippet}
<Rad pocet={fronta.z.length} polozka={(i) => { const x = fronta.z[i]; if (!x) return undefined; const s = skladba(x.id); return { k: x.k, nazov: s.nazov, autor: s.album.autor } }} teraz={fronta.i} bezi={app.hra_bezi} sucet={`${pocetSkladieb(fronta.z.length)}, ešte ${trvanie(ostava)}`}
  nahodne={fronta.nahodne} opakovat={fronta.opakovat || ''} {prepniNahodne} {prepniOpakovat} hraj={(i) => (i === fronta.i ? (app.hra_bezi = !app.hra_bezi) : pustZFronty(i))} {presun} {odober} ponuka={(e, i) => ponukaSkladby(e, fronta.z[i]!.id)}
  uloz={() => novyZoznam('Nový zoznam', [...new Set(fronta.z.map((x) => x.id))])} vyprazdni={() => { fronta.z.splice(fronta.i + 1); fronta.z.splice(0, fronta.i); fronta.i = 0 }} {obal} {prazdne} pohyb={app.ano.pohyb} />
