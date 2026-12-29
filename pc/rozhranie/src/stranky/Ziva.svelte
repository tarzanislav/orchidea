<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import ZivaTv from '../komponenty/program/ZivaTv.svelte'
  import type { PraveTv, StanicaTv, UsekTv } from '../komponenty/program/tv'
  import { S, trvanie } from '../lib/slovnik'
  import { app, chod, hraj, hrajStanicu, oblubenaStanica, oznam, staniceSkupiny, stiahni, zobraz, zvacsi } from '../lib/stav.svelte'
  import { TERAZ, cas, cast, dalej, programDna, skupiny, stanice, teraz, type Relacia, type Stanica } from '../lib/udaje'
  import { relaciaTv, stanicaNavrhu, zdroj } from '../navrh/program.svelte'
  // raw: porovnáva sa s položkami zoznamu, preto nesmie byť obalená
  let vyb = $state.raw<Stanica>(stanice[4]!)
  let pred = $state(0)
  const najdi = (s: StanicaTv) => stanice.find((x) => x.id === s.id)!
  $effect.pre(() => { const s = stanice.find((x) => x.id === app.hra?.stanica?.id); if (s) { vyb = s; pred = 0 } })
  const dni = $derived(['Dnes', 'Včera', 'so 26. 12.', 'pi 25. 12.', 'št 24. 12.', 'st 23. 12.', 'ut 22. 12.'].slice(0, vyb.program.length ? Math.min(7, vyb.archiv + 1) : 1))
  const program = $derived(programDna(vyb, pred).filter((x) => pred || x.do > TERAZ - 90).map((x) => relaciaTv(vyb, x, pred)))
  const r = $derived(teraz(vyb))
  const usek = (x?: Relacia): UsekTv | null => (x ? { od: x.od, do: x.do, cas: cas(x.od), casDo: cas(x.do), nazov: x.nazov, cast: cast(x) } : null)
  const prave = (s: StanicaTv): PraveTv => { const x = najdi(s); return { teraz: usek(teraz(x)), dalej: usek(dalej(x)) } }
  function zArchivu(x: Relacia) { hraj({ druh: 'tv', nazov: vyb.nazov, pod: `Z archívu, ${dni[pred]!.toLowerCase()} ${cas(x.od)}`, stanica: vyb }, true); oznam(`${x.nazov}: prehráva sa z archívu`) }
  const stiahniRel = (x: Relacia) => stiahni({ nazov: x.nazov, pod: `Z archívu stanice ${vyb.nazov} · ${dni[pred]!.toLowerCase()} ${cas(x.od)}`, scena: vyb.scena, paleta: vyb.paleta, gb: 2.4 })
</script>

{#snippet obraz(s: StanicaTv)}{@const x = najdi(s)}<Obraz scena={x.scena} paleta={x.paleta} />{/snippet}
{#snippet prazdne()}<Prazdne ikona="hviezda" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Klikni na hviezdičku pri stanici alebo si ho zostav naraz."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => (app.skupina = 'Všetky')}>{S.vsetko}</button></Prazdne>{/snippet}

<ZivaTv kluc={app.skupina} nadpis={app.skupina === 'Všetky' ? 'Živá TV' : app.skupina} stanice={staniceSkupiny(app.skupina).map((s) => stanicaNavrhu(s.id))} {prave}
  vyb={stanicaNavrhu(vyb.id)} vyber={(s) => { vyb = najdi(s); pred = 0 }} moj={(s) => app.mojProgram.includes(s.id)} prepniMoj={(s) => oblubenaStanica(s.id)}
  pohlad={app.pohlad} velkost={app.velkost} {zobraz} skupiny={skupiny.map((s) => ({ id: s, text: s }))} skupina={app.skupina} zmenSkupinu={(s) => (app.skupina = s)} uzke={app.uzke} spi={!!app.velky || !!app.hladanie} zostavit={app.skupina === 'Môj program' && app.mojProgram.length ? () => chod('mojprogram') : undefined}
  {obraz} prehravac={{ hra: app.hra?.druh === 'tv' && !app.velky ? app.hra.stanica!.id : null, bezi: app.hra_bezi, hraj: (s, cele) => hrajStanicu(najdi(s), cele), prepni: () => (app.hra_bezi = !app.hra_bezi), zvacsi: () => zvacsi(true) }}
  r={r ? relaciaTv(vyb, r) : null} {program} dni={dni.map((d, i) => ({ id: String(i), text: d }))} den={String(pred)} zmenDen={(d) => (pred = +d)} zostava={(t) => trvanie(t - TERAZ)} kresby={app.ano.kresby} {prazdne}>
  {#snippet akcie()}<button class="tl hlavne" onclick={() => hrajStanicu(vyb, false)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{#if r && vyb.archiv}<button class="tl" onclick={() => { hrajStanicu(vyb); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button><button class="tl ikona" onclick={() => stiahniRel(r)} aria-label={S.stiahnut} title="Stiahnuť, keď sa relácia skončí"><Ikona meno="stiahnut" v={18} /></button>{/if}{/snippet}
  {#snippet akcieRiadku(t, st)}{@const x = zdroj(t)[1]}
    {#if st === 'bolo' && vyb.archiv}<button onclick={() => zArchivu(x)} aria-label={`${S.prehrat} ${x.nazov}`} title="Prehrať z archívu"><Ikona meno="hrat" v={17} /></button><button onclick={() => stiahniRel(x)} aria-label={`${S.stiahnut} ${x.nazov}`} title={S.stiahnut}><Ikona meno="stiahnut" v={17} /></button>
    {:else if st === 'bude'}<button onclick={() => oznam(`Pripomeniem ti ${x.nazov} päť minút vopred`)} aria-label={`${S.pripomenut} ${x.nazov}`} title={S.pripomenut}><Ikona meno="zvonec" v={17} /></button>{/if}{/snippet}
</ZivaTv>
