<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Filtre, { ZIADNE, type HodnotyFiltrov } from '../komponenty/kinovna/Filtre.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Pismena from '../komponenty/Pismena.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Pokracovat from '../komponenty/Pokracovat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { RADENIE } from '../lib/radenie'
  import { S } from '../lib/slovnik'
  import { app, cisty, hrajTitul, otvor, oznam, titulyTematickeho, type Stranka } from '../lib/stav.svelte'
  import { otvorPonuku, prepniZoznam, zapnuty } from '../lib/ponuka.svelte'
  import { obdobieText } from '../lib/tematicke'
  import { KATEGORIE, podrobnosti, tituly, vZdroji, type Titul } from '../lib/udaje'
  let { co }: { co: Stranka } = $props()
  const K = (t: Titul) => vZdroji(t, 'Kinovna')
  // svelte-ignore state_referenced_locally – stránka sa pri zmene výberu vytvorí nanovo
  const tem = co === 'tematicky' ? app.tematicke.find((z) => z.id === app.tematicky) : undefined
  // svelte-ignore state_referenced_locally
  const [nadpis, patri] = ({
    tvfilmy: ['Filmy', (t) => t.druh === 'film' && vZdroji(t, 'IPTV')], tvserialy: ['Seriály', (t) => t.druh === 'serial' && vZdroji(t, 'IPTV')],
    filmy: ['Filmy', (t) => t.druh === 'film' && K(t)], serialy: ['Seriály', (t) => t.druh === 'serial' && K(t)], nahodny: ['Náhodný výber', K],
    rozpozerane: ['Rozpozerané', (t) => !!t.priebeh && K(t)], oblubene: ['Obľúbené', (t) => app.oblubeneTituly.includes(t.id)], chcem: ['Chcem vidieť', (t) => app.chcem.includes(t.id)],
    tematicky: [tem?.nazov ?? '', (t) => !!tem && titulyTematickeho(tem).includes(t)],
  } as Partial<Record<Stranka, [string, (t: Titul) => boolean]>>)[co]!
  // svelte-ignore state_referenced_locally
  const iptv = co === 'tvfilmy' || co === 'tvserialy', nahodny = co === 'nahodny', druh = co === 'tvserialy' ? 'serial' : 'film'
  const slovo = (s: string) => s.split(' ')[0]!
  const VELKE = (s: string) => s[0]!.toUpperCase() + s.slice(1)

  // svelte-ignore state_referenced_locally
  const kresba = tem?.kresba
  let mriezka: Mriezka | undefined = $state()
  let radenie = $state('pridane')
  let f = $state(ZIADNE())
  let pocet = $state(10)
  let losov = $state(1)
  let sablony = $state<[string, Partial<HodnotyFiltrov>][]>([['Rodinný večer', { zaner: ['Rodinný'], zvuk: ['český', 'slovenský'] }], ['Krimi s českým zvukom', { zaner: ['Krimi', 'Triler'], zvuk: ['český'] }]])

  const moje = $derived(tituly.filter(patri))
  const rozsah = $derived(iptv && app.kategoria[druh] !== 'Všetky' ? moje.filter(KATEGORIE[druh].find(([n]) => n === app.kategoria[druh])?.[1] ?? (() => true)) : moje)
  const jedinecne = (h: (t: Titul) => string[]) => [...new Set(moje.flatMap(h))].sort((a, b) => a.localeCompare(b, 'sk'))
  const moznosti = $derived<Partial<HodnotyFiltrov>>({ druh: ['Film', 'Seriál'], zaner: jedinecne((t) => t.zaner), krajina: jedinecne((t) => [podrobnosti(t).krajina]), zvuk: jedinecne((t) => t.zvuk.map(slovo)), titulky: ['české', 'slovenské'], jazyk: jedinecne((t) => [podrobnosti(t).jazyk]) })
  /* V jednom filtri platí „alebo“, medzi filtrami „a zároveň“. */
  const sedi = (t: Titul) => {
    const p = podrobnosti(t), je = (v: string[], h: string[]) => !v.length || h.some((x) => v.includes(x))
    return je(f.druh, [t.druh === 'film' ? 'Film' : 'Seriál']) && je(f.zaner, t.zaner) && je(f.krajina, [p.krajina]) && je(f.zvuk, t.zvuk.map(slovo)) && je(f.titulky, t.titulky.map(slovo)) && je(f.jazyk, [p.jazyk])
  }
  const zoznam = $derived.by(() => {
    const z = rozsah.filter(sedi)
    if (nahodny) return z.map((t, i) => [((i + 3) * 7919 * losov) % 101, t] as const).sort((a, b) => a[0] - b[0]).slice(0, pocet).map((x) => x[1])
    const [k, naopak] = [radenie.replace('-', ''), radenie.endsWith('-')]
    if (k === 'rok') z.sort((a, b) => b.rok - a.rok); else if (k === 'nazov') z.sort((a, b) => a.nazov.localeCompare(b.nazov, 'sk')); else if (k === 'hodnotenie') z.sort((a, b) => b.hodnotenie - a.hodnotenie)
    return naopak ? z.reverse() : z
  })
  const rozpozerane = $derived(iptv && app.kategoria[druh] === 'Všetky' ? moje.filter((t) => t.priebeh) : [])
  /* Pri zoradení podľa názvu sa dá skočiť na písmeno. */
  const pismeno = (t: Titul) => cisty(t.nazov)[0]!.toUpperCase()
  const pismena = $derived(radenie.startsWith('nazov') && !nahodny ? [...new Set(zoznam.map(pismeno))] : [])
  function uloz(n: string, x: HodnotyFiltrov) { sablony = [...sablony.filter((s) => s[0] !== n), [n, { ...x }]]; oznam(`Filtre sú uložené ako ${n}`) }
</script>

<div class="stranka" class:s-pismenami={pismena.length > 1}>
  <div class="hlava">
    {#if kresba && app.ano.kresby}<Kresba meno={kresba} v={76} />{/if}<h1>{iptv && app.kategoria[druh] !== 'Všetky' ? app.kategoria[druh] : nadpis}</h1><span class="tlmene cisla">{nahodny ? '' : zoznam.length}</span>{#if tem}<span class="tlmene">{tem.kedy.druh === 'stale' ? 'po celý rok' : `ukazuje sa ${obdobieText(tem.kedy)}`}</span>{/if}<span class="volno"></span>
    {#if tem}{#if !zapnuty(tem)}<button class="tl" onclick={() => prepniZoznam(tem)}>Vypnutý, zapnúť</button>{/if}<button class="tl tiche ikona" data-ponuka onclick={(e) => otvorPonuku(e, tem)} aria-haspopup="menu" aria-label="Možnosti zoznamu" title="Možnosti"><Ikona meno="viac" v={20} /></button>{/if}
    {#if nahodny}
      <button class="tl hlavne" onclick={() => losov++}><Ikona meno="kocka" v={18} />Ďalšie návrhy</button>
    {:else}
      <Vyber nazov="Zoradiť" popis={false} vpravo moznosti={RADENIE} vybrane={[radenie]} zmen={(v) => (radenie = v[0]!)} />
    {/if}
  </div>

  {#if !iptv}<Filtre {f} {moznosti} zmen={(x) => (f = x)} ulozene={sablony} {uloz} pocet={nahodny ? { n: pocet, zmen: (n) => (pocet = n) } : undefined} />{/if}

  {#if rozpozerane.length}
    <Pokracovat hra tituly={rozpozerane.map((t) => ({ id: t.id, nazov: t.nazov, pod: `${t.diel ? `${t.diel} · ` : ''}zostáva ${t.zostava}`, podiel: t.priebeh! }))} otvor={(i) => hrajTitul(rozpozerane[i]!)}>{#snippet obraz(i: number)}<Obraz scena={rozpozerane[i]!.scena} paleta={rozpozerane[i]!.paleta} />{/snippet}</Pokracovat>
    <h2>Všetky {druh === 'film' ? 'filmy' : 'seriály'}</h2>
  {/if}
  <Mriezka pocet={zoznam.length} bind:this={mriezka}>{#snippet prvok(i: number)}<Plagat t={zoznam[i]!} />{/snippet}</Mriezka>
  {#if !zoznam.length}
    {#if !moje.length}<Prazdne ikona={co === 'chcem' ? 'zalozka' : 'hviezda'} kresba="prazdny-stol" nadpis="Tu zatiaľ nič nie je" text={co === 'chcem' ? 'Pri filme alebo seriáli klikni na záložku a nájdeš ho tu.' : 'Pri filme alebo seriáli klikni na hviezdičku a nájdeš ho tu.'} />
    {:else}<Prazdne ikona="filter" nadpis="Takému výberu nič nezodpovedá" text="Skús ubrať niektorý filter."><button class="tl" onclick={() => { f = ZIADNE(); if (iptv) app.kategoria[druh] = 'Všetky' }}>{S.vsetko}</button></Prazdne>{/if}
  {:else if nahodny}<p class="pata"><button class="tl" onclick={() => otvor(zoznam[(losov * 3) % zoznam.length]!)}>Vybrať náhodný titul</button></p>{/if}
  {#if pismena.length > 1}<Pismena {pismena} skoc={(p) => mriezka?.skoc(zoznam.findIndex((t) => pismeno(t) === p))} />{/if}
</div>

<style>
  .hlava { margin-bottom: 14px; }
  .s-pismenami { padding-right: 56px; }
  h2 { margin: 0 0 12px; }
  .pata { margin-top: 26px; }
  @media (max-width: 640px) { .s-pismenami { padding-right: 16px; } }
</style>
