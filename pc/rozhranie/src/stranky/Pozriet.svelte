<script lang="ts">
  import Obraz from '../komponenty/Obraz.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import PozrietTv, { type PolozkaPozriet } from '../komponenty/program/PozrietTv.svelte'
  import { trvanie } from '../lib/slovnik'
  import { app, chod, hraj, hrajStanicu, prepniPozriet, stiahni } from '../lib/stav.svelte'
  import { TERAZ, cas, stanice, type Relacia, type Stanica } from '../lib/udaje'
  import { stanicaNavrhu } from '../navrh/program.svelte'
  /** Na zhliadnutie s vymyslenými údajmi. */
  const polozky = $derived(app.pozriet.flatMap(({ stanica, od }) => { const s = stanice.find((x) => x.id === stanica), r = s?.program.find((x) => x.od === od); return s && r ? [{ s, r }] : [] }).sort((a, b) => a.r.od - b.r.od))
  function prehraj(s: Stanica, r: Relacia) { if (r.do > TERAZ) hrajStanicu(s); else hraj({ druh: 'tv', nazov: s.nazov, pod: `Z archívu, dnes ${cas(r.od)}`, stanica: s }, true) }
  const polozka = ({ s, r }: { s: Stanica; r: Relacia }): PolozkaPozriet => ({
    id: s.id + r.od, s: stanicaNavrhu(s.id), nazov: r.nazov, riadok: `${s.nazov} · dnes ${cas(r.od)} – ${cas(r.do)} · ${trvanie(r.do - r.od)}`,
    ...(r.od <= TERAZ ? { prehraj: () => prehraj(s, r) } : { poznamka: { ikona: 'zvonec', text: 'Pripomeniem 5\u00a0minút vopred' } }),
    stiahnut: { neda: s.archiv ? undefined : 'Stanica nemá archív', urob: () => stiahni({ nazov: r.nazov, pod: `Z archívu stanice ${s.nazov} · dnes ${cas(r.od)}`, scena: s.scena, paleta: s.paleta, gb: 2.4 }) }, odober: () => prepniPozriet(s.id, r.od),
  })
</script>

{#snippet obraz(p: PolozkaPozriet)}{@const s = stanice.find((x) => x.id === p.s.id)!}<Obraz scena={s.scena} paleta={s.paleta} />{/snippet}
{#snippet prazdne()}<Prazdne ikona="oko" kresba="po-skonceni-vysielania" nadpis="Zatiaľ tu nič nie je" text="V TV programe zapni hore Na zhliadnutie a poklikaj relácie, ktoré chceš vidieť."><button class="tl hlavne" onclick={() => chod('program')}>Otvoriť TV program</button></Prazdne>{/snippet}

<PozrietTv skupiny={[{ nadpis: 'Prehrať môžeš hneď', polozky: polozky.filter(({ r }) => r.od <= TERAZ).map(polozka) }, { nadpis: 'Ešte len príde', polozky: polozky.filter(({ r }) => r.od > TERAZ).map(polozka) }]} pridaj={() => chod('program')}
  veta={app.ano.histra ? 'Zoznam sa zapisuje aj do Histry, do zoznamu Z TV programu – chcem vidieť.' : 'Po pripojení Histry sa bude zapisovať aj tam.'} {obraz} {prazdne} />
