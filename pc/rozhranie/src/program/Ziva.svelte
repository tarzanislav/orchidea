<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import PlochaStanice from '../komponenty/program/PlochaStanice.svelte'
  import type { RelaciaTv, StanicaTv } from '../komponenty/program/tv'
  import ZivaTv from '../komponenty/program/ZivaTv.svelte'
  import { trvanie } from '../lib/slovnik'
  import AkcieRelacie from './AkcieRelacie.svelte'
  import BezStanic from './BezStanic.svelte'
  import { hra, hrajRelaciu, hrajStanicu } from './hra.svelte'
  import { obraz as plocha } from './obraz.svelte'
  import { archiv, klik, oz, vofronte, type Skutocna, type Ucel } from './oznacenie.svelte'
  import { MOJ, VSETKY, vyber } from './stanice.svelte'
  import { app, chod, menoDna, obnov, zmenMoje } from './stav.svelte'
  import { mapaStanic, relaciaTv, skupinyTv } from './tv.svelte'
  import { ziva } from './zivaUdaje.svelte'
  /* Živá TV: stránka je tá istá ako v návrhu, tu dostane skutočné stanice. */
  const DNI = 7, DOZADU = 90 * 60
  const mapa = mapaStanic()
  const stanice = $derived(vyber.stanice.map((s) => mapa.podla.get(s.kluc)!))
  const vyb = $derived(mapa.podla.get(ziva.vyb ?? '') ?? stanice[0])
  $effect(() => { if (vyb && vyb.id !== ziva.vyb) ziva.vyber(vyb.id) })
  const moje = $derived(new Set(vyber.moje.map((s) => s.kluc)))
  const relacie = $derived(vyb && ziva.program ? ziva.program.map((x) => relaciaTv(vyb, x, ziva.den)) : null)
  const program = $derived(relacie?.filter((x) => ziva.den || x.do > ziva.teraz - DOZADU) ?? null)
  /* Podrobnosti toho, čo beží, ostanú aj pri prezeraní staršieho dňa. */
  let bezi = $state.raw<Skutocna | null>(null)
  $effect(() => { if (!ziva.den && relacie) bezi = relacie.find((x) => x.teraz) ?? null })
  const r = $derived(bezi && bezi.s.id === vyb?.id && bezi.do > ziva.teraz ? bezi : null)
  const dni = $derived(Array.from({ length: Math.min(DNI, (vyb?.archiv ?? 0) + 1) }, (_, i) => ({ id: String(-i), text: menoDna(-i) })))
  const text = $derived(hra.s?.stav === 'chyba' ? `${hra.s.chyba?.text ?? 'Nehrá'}` : hra.s?.stav === 'nacitava' ? 'Pripájam sa …' : undefined)
  const nadpis = $derived(vyber.hladat ? `Nájdené pre „${vyber.hladat}“` : vyber.skupina === VSETKY ? 'Živá TV' : skupinyTv().find((s) => s.id === vyber.skupina)?.text ?? 'Živá TV')
  $effect(() => {
    if (!Number.isFinite(ziva.koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(20, ziva.koniec - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  $effect(() => { const c = setInterval(() => ziva.hodiny(), 30000); return () => clearInterval(c) })
  const RIADOK: { u: Ucel; ikona: 'stiahnut' | 'oko'; ano: string; nie: string }[] = [{ u: 'stiahnut', ikona: 'stiahnut', ano: 'Stiahnuť', nie: 'Odobrať z Na stiahnutie' }, { u: 'pozriet', ikona: 'oko', ano: 'Na zhliadnutie', nie: 'Odobrať z Na zhliadnutie' }]
  const vArchive = (s: Skutocna) => s.x.stiahnute || s.od > ziva.teraz - archiv(s.s.id) * 86400
  const je = (u: Ucel, s: Skutocna) => (u === 'stiahnut' ? vofronte(s.x) : s.x.zhliadnut)
</script>

{#snippet obraz(s: StanicaTv)}{#if !(plocha.vPaneli && hra.obraz && hra.stanica === s.id)}<PlochaStanice {s} />{/if}{/snippet}
{#snippet prazdne()}<BezStanic />{/snippet}
{#snippet akcie(t: RelaciaTv | null)}{#if t}<AkcieRelacie s={t as Skutocna} kratko />{/if}{/snippet}
{#snippet akcieRiadku(t: RelaciaTv, st: 'bolo' | 'teraz' | 'bude')}{@const s = t as Skutocna}{#if st === 'bolo' && vArchive(s)}<button onclick={() => hrajRelaciu(s.s.id, s.od, s.do)} aria-label={`Prehrať z archívu: ${s.nazov}`} title="Prehrať z archívu"><Ikona meno="hrat" v={17} /></button>{/if}{#each RIADOK as { u, ikona, ano, nie } (u)}{#if !oz.neda(u, s)}<button aria-pressed={je(u, s)} onclick={() => klik(u, s)} aria-label={`${je(u, s) ? nie : ano}: ${s.nazov}`} title={je(u, s) ? nie : ano}><Ikona meno={ikona} v={17} /></button>{/if}{/each}{/snippet}

<ZivaTv kluc={`${vyber.skupina} ${vyber.hladat}`} {nadpis} {stanice} prave={(s) => ziva.prave(s.id)} vidno={ziva.vidno} {vyb} vyber={(s) => ziva.vyber(s.id)}
  moj={vyber.bez ? undefined : (s) => moje.has(s.id)} prepniMoj={(s) => zmenMoje(moje.has(s.id) ? [...moje].filter((k) => k !== s.id) : [...moje, s.id])}
  pohlad={ziva.pohlad} velkost={ziva.velkost} zobraz={ziva.zobraz} skupiny={skupinyTv()} skupina={vyber.skupina} zmenSkupinu={(s) => vyber.vyber(s)} zostavit={!vyber.bez && !vyber.hladat && vyber.skupina === MOJ && stanice.length ? () => chod('mojprogram') : undefined}
  {obraz} spi={app.velky} prehravac={vyber.bez ? undefined : { hra: plocha.vPaneli ? hra.stanica : null, bezi: hra.bezi, hraj: hrajStanicu, prepni: hra.prepni, zvacsi: hra.zvacsi, miesto: plocha.panel, text }}
  {r} {program} {dni} den={String(ziva.den)} zmenDen={(d) => ziva.vyber(vyb!.id, +d)} zostava={(t) => trvanie(Math.max(1, Math.round((t - ziva.teraz) / 60)))} {akcie} {akcieRiadku} {prazdne} />
