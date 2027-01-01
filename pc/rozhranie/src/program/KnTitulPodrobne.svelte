<script lang="ts">
  /* Podrobnosti filmu alebo seriálu z Kinovny. Zo servera sa pýtajú až tu; názov a plagát sú hneď zo zoznamu. */
  import { untrack } from 'svelte'
  import DetailTitulu from '../komponenty/DetailTitulu.svelte'
  import Diely, { type Diel } from '../komponenty/Diely.svelte'
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import DoZoznamu from '../komponenty/kinovna/DoZoznamu.svelte'
  import Verzie from '../komponenty/kinovna/Verzie.svelte'
  import Tvorcovia from '../komponenty/Tvorcovia.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, trvanie, velkost } from '../lib/slovnik'
  import { hra } from './hra.svelte'
  import { obrazky, titulKn, znacky, type Znacka } from './kn.svelte'
  import KnKarta from './KnKarta.svelte'
  import { zoznamy } from './knStrany.svelte'
  import { prikaz, type KnDetail, type KnDiel, type KnPodrobne, type KnSeria, type KnTitul, type VodPozadie } from './most'
  import { Odlozene } from './odlozene.svelte'
  import { app, chod } from './stav.svelte'
  let { zaklad, spat, otvor }: { zaklad: KnTitul; spat: () => void; otvor: (t: KnTitul) => void } = $props()
  let p = $state.raw<KnPodrobne | null>(null), chyba = $state(''), pozadie = $state('')
  let vybrana = $state<number | null>(null), nacitane = $state.raw<Record<string, KnSeria>>({}), chybaSerie = $state('')
  const t = $derived<KnTitul>(p ?? zaklad), serial = $derived(t.druh === 'serial')
  const minuty = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
  const velke = (x: string) => x && x[0]!.toUpperCase() + x.slice(1)

  /* ---- údaje ---- */
  let caka = false
  async function nacitaj(znova = false) {
    chyba = ''
    try {
      const o = await prikaz<KnDetail>('kn_detail', { kluc: zaklad.kluc, znova })
      caka = o.nacitava
      if (o.nacitava) return
      p = o
      if (!o.pozadie || pozadie) return
      const q = await prikaz<VodPozadie>('kn_pozadie', { kluc: zaklad.kluc })
      pozadie = q.obrazok ?? ''
      caka = q.nacitava
    } catch (e) { chyba = (e as Error).message; caka = false }
  }
  /* Každá udalosť programu obnoví sťahovanie; podľa toho sa dopýta len na to, čo ešte neprišlo. */
  $effect(() => { void app.stahovanie; untrack(() => { if (caka) void nacitaj(); if (cakaSeria) void nacitajSeriu(cakaSeria) }) })
  $effect(() => { void [znacky.zmena, hra.zmena]; untrack(() => { nacitane = {}; void nacitaj() }) })

  /* ---- série: diely ostatných sérií sa vypýtajú, až keď si ich človek vyberie ---- */
  const seria = $derived.by(() => { const z = p?.serie, s = z?.find((x) => x.cislo === (vybrana ?? p?.seria)) ?? z?.find((x) => x.cislo > 0) ?? z?.[0]; return s && !s.nacitane ? (nacitane[s.kluc] ?? s) : s })
  let cakaSeria = ''
  async function nacitajSeriu(kluc: string, znova = false) {
    chybaSerie = ''
    try {
      const o = await prikaz<{ nacitava: boolean; serie: KnSeria[] }>('kn_seria', { kluc, znova })
      cakaSeria = o.nacitava ? kluc : ''
      const s = o.serie[0]
      if (s?.nacitane) nacitane = { ...nacitane, [kluc]: s }
    } catch (e) { cakaSeria = ''; if (seria?.kluc === kluc) chybaSerie = (e as Error).message }
  }
  $effect(() => { const s = seria; if (s && !s.nacitane) untrack(() => void nacitajSeriu(s.kluc)) })
  const menoSerie = (n: number) => (n ? `${n}. séria` : 'Špeciály'), serii = (n: number) => `${n} ${n === 1 ? 'séria' : n < 5 ? 'série' : 'sérií'}`
  const kde = $derived.by(() => { for (const s of p?.serie ?? []) { const d = s.diely.find((x) => x.kluc === p?.pokracovat); if (d) return { s, d } } return null })
  const dielZnacka = (d: KnDiel) => znacky.je(d, 'pozrete')
  const diel = (d: KnDiel): Diel => { const pozrete = dielZnacka(d); return { id: d.kluc, cislo: d.cislo, nazov: d.nazov ?? 'diel', udaj: [d.dlzka_s ? minuty(d.dlzka_s) : '', d.rozpozerane && !pozrete ? (d.zostava_min ? `zostáva ${trvanie(d.zostava_min)}` : 'rozpozerané') : '', d.dostupny ? '' : 'súbor na serveri chýba'].filter(Boolean).join(', '), opis: d.opis, podiel: pozrete ? 1 : (d.rozpozerane ?? 0), pozrete, chyba: !d.dostupny || t.zamknute } }
  const dielZ = (id: string) => seria!.diely.find((d) => d.kluc === id)!

  /* ---- prehrávanie: verzia, zvuk a titulky len tohto filmu ---- */
  let verzia = $state('auto'), zvuk = $state('auto'), titulky = $state('auto')
  const predvolena = $derived(p?.verzie.find((v) => v.predvolena) ?? p?.verzie[0]), v = $derived(p?.verzie.find((x) => x.id === verzia) ?? predvolena)
  const jazyky = $derived([...new Map((v?.titulky ?? []).filter((x) => x.jazyk).map((x) => [x.jazyk!, x.meno]))])
  const nejde = $derived(t.zamknute || (!!p && !serial && !!p.verzie.length && !p.verzie.some((x) => x.dostupna)))
  function hrajFilm(z: { od_ms?: number } = {}, ktora = verzia) {
    const id = ktora !== 'auto' ? ktora : zvuk !== 'auto' ? v?.id : undefined
    hra.pust({ druh: 'kn_film', kluc: t.kluc, ...(id ? { verzia: id } : {}), ...(zvuk !== 'auto' && id === v?.id ? { zvuk: +zvuk } : {}), ...(titulky !== 'auto' ? { titulky } : {}) }, { nazov: t.nazov, ...z })
  }
  const hrajDiel = (kluc: string, z: { od_ms?: number } = {}) => hra.pust({ druh: 'kn_diel', kluc }, { nazov: t.nazov, ...z })

  /* ---- zoznamy ---- */
  const vZozname = new Odlozene(), vsetky = $derived(zoznamy.vlastne.filter((z) => z.smie_upravit))
  const je = (id: string) => !!p?.zoznamy.includes(id)
  const prepniZoznam = (id: string) => vZozname.prepni(id, je(id), async (ano) => { await zoznamy.uprav(ano ? 'pridaj' : 'odober', { id, kluc: t.kluc }); await nacitaj() })
  $effect(() => { void app.stahovanie; untrack(() => { if (zoznamy.nacitava) void zoznamy.nacitaj() }) })

  const plagat = $derived(obrazky.daj('plagat', t.kluc))
  const udaje = $derived([t.rok ? String(t.rok) : null, p?.dlzka_s && !serial ? minuty(p.dlzka_s) : null, serial && p?.serie.length ? serii(p.serie.filter((s) => s.cislo > 0).length || p.serie.length) : null, p?.zanre.length ? p.zanre.join(', ') : t.zaner, p?.krajina, p?.vek].filter(Boolean) as string[])
  const herci = $derived(!p ? [] : p.obsadenie.length ? p.obsadenie.slice(0, 12).map((o) => ({ meno: o.meno, postava: o.postava ?? undefined })) : p.herci.slice(0, 12).map((meno) => ({ meno })))
  const ludia = $derived(([['Réžia', p?.rezia], ['Scenár', p?.scenar], ['Hudba', p?.hudba], ['Kamera', p?.kamera]] as [string, string | null | undefined][]).filter((x): x is [string, string] => !!x[1]))
  $effect(() => obrazky.ukaz({ plagat: [...(t.plagat ? [t.kluc] : []), ...(p?.podobne ?? []).filter((x) => x.plagat || x.serial).map((x) => titulKn(x).kluc)], siroky: seria?.diely.filter((d) => d.obrazok).map((d) => d.kluc) ?? [] }))
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !app.velky && !e.defaultPrevented) spat() }} onmouseup={(e) => { if (e.button === 3 && !app.velky && !e.defaultPrevented) { e.preventDefault(); spat() } }} />

{#snippet obraz()}{#if pozadie}<img class="siroky" src={pozadie} alt="" />{:else if plagat}<img class="rozmazany" src={plagat} alt="" />{/if}{/snippet}
{#snippet popis()}{#if chyba}<p class="zle" role="alert">{chyba} <button class="odkaz" onclick={() => nacitaj(true)}>Skúsiť znova</button></p>{:else if !p}<p class="bezi">Načítavam podrobnosti …</p>{:else if p.opis}{p.opis}{:else}<span class="tlmene">Opis k tomuto titulu Kinovna nemá.</span>{/if}{/snippet}
{#snippet prepinac(co: Znacka, meno: string, zapni: string, vypni: string, ikona: MenoIkony, plna: MenoIkony)}{@const ano = znacky.je(t, co)}<button class="tl ikona velke" aria-pressed={ano} onclick={() => znacky.prepni(t, co)} aria-label={meno} title={ano ? vypni : zapni}><Ikona meno={ano ? plna : ikona} /></button>{/snippet}
{#snippet akcie()}
  {#if serial}{#if kde}<button class="tl hlavne velke" disabled={nejde || !kde.d.dostupny} onclick={() => hrajDiel(kde.d.kluc)}><Ikona meno="hrat" />{!kde.d.rozpozerane && kde.d.cislo === 1 && kde.s.cislo <= 1 ? S.prehrat : `${S.pokracovat}, ${kde.s.cislo ? `${kde.s.cislo}. séria, ` : ''}${kde.d.cislo}. diel`}</button>{/if}
    {#if kde?.d.rozpozerane}<button class="tl velke" disabled={nejde || !kde.d.dostupny} onclick={() => hrajDiel(kde.d.kluc, { od_ms: 0 })}>{S.odZaciatku}</button>{/if}
  {:else}<button class="tl hlavne velke" disabled={nejde} onclick={() => hrajFilm()}><Ikona meno="hrat" />{!t.rozpozerane ? S.prehrat : t.zostava_min ? `${S.pokracovat}, zostáva ${trvanie(t.zostava_min)}` : S.pokracovat}</button>
    {#if t.rozpozerane}<button class="tl velke" disabled={nejde} onclick={() => hrajFilm({ od_ms: 0 })}>{S.odZaciatku}</button>{/if}{/if}
  {@render prepinac('pozrete', 'Pozreté', 'Označiť ako pozreté', 'Označiť ako nepozreté', 'oko', 'fajka')}
  {@render prepinac('oblubene', 'Obľúbené', 'Pridať k obľúbeným', 'Odobrať z obľúbených', 'hviezda', 'plna')}
  {@render prepinac('chcem', 'Chcem vidieť', 'Pridať do Chcem vidieť', 'Odobrať z Chcem vidieť', 'zalozka', 'zalozkaplna')}
  {#if p}<DoZoznamu zoznamy={vsetky.map((z) => ({ id: z.id, nazov: z.nazov, je: vZozname.je(z.id, je(z.id)) }))} prepni={prepniZoznam} otvor={() => void zoznamy.nacitaj()} stav={zoznamy.chyba || (zoznamy.vsetky ? '' : 'Načítavam zoznamy …')} novy={() => chod('knzoznamy')} />{/if}
{/snippet}
{#snippet volby()}
  {#if t.zamknute}<p class="zle">Tento titul tvoj účet v Kinovni nesmie prehrať.</p>
  {:else if nejde}<p class="zle">Súbor tohto filmu teraz na serveri nie je.</p>
  {:else if v}<div class="volby">
    {#if p!.verzie.length > 1}<Vyber nazov="Verzia" moznosti={[{ id: 'auto', text: `Automaticky, ${predvolena!.nazov}` }, ...p!.verzie.filter((x) => x.dostupna).map((x) => ({ id: x.id, text: x.nazov, pod: [x.kvalita, x.bajtov && velkost(x.bajtov / 1e9)].filter(Boolean).join(', ') }))]} vybrane={[verzia]} zmen={(x) => { verzia = x[0]!; zvuk = 'auto' }} />{/if}
    {#if v.zvuk.length > 1}<Vyber nazov="Zvuk" moznosti={[{ id: 'auto', text: 'Automaticky', pod: 'Poradie jazykov je v Nastaveniach' }, ...v.zvuk.map((z) => ({ id: String(z.id), text: velke(z.meno), pod: z.podrobnosti }))]} vybrane={[zvuk]} zmen={(x) => (zvuk = x[0]!)} />{/if}
    {#if v.titulky.length}<Vyber nazov="Titulky" moznosti={[{ id: 'auto', text: 'Automaticky', pod: 'Podľa Nastavení' }, { id: 'nikdy', text: 'Vypnuté' }, ...jazyky.map(([id, text]) => ({ id, text: velke(text) }))]} vybrane={[titulky]} zmen={(x) => (titulky = x[0]!)} />{/if}
  </div>
  {:else if serial && p}<p class="male tlmene">Zvuk a titulky vyberá program sám, zmeníš ich pri prehrávaní.</p>{/if}
{/snippet}
{#snippet ukazka(d: Diel)}{#if obrazky.daj('siroky', d.id)}<img src={obrazky.daj('siroky', d.id)} alt="" />{:else}<span class="cislo cisla">{d.cislo}</span>{/if}{/snippet}
{#snippet stavSerie()}{#if chybaSerie}<p class="zle" role="alert">{chybaSerie} <button class="odkaz" onclick={() => nacitajSeriu(seria!.kluc, true)}>Skúsiť znova</button></p>{:else if !seria!.nacitane}<p class="bezi">Načítavam diely …</p>{/if}{/snippet}

<DetailTitulu {obraz} plagat={pozadie || p?.pozadie !== false ? undefined : plagat} prelet {spat} nazov={t.nazov} povodny={p?.povodny} hodnotenie={t.hodnotenie} {udaje} {popis} {akcie} {volby}>
  {#if serial && p && !p.serie.length}<p class="tlmene">Kinovna k tomuto seriálu nemá žiadne diely.</p>{/if}
  {#if serial && seria}
    <Diely serie={p!.serie.map((s) => ({ id: s.cislo, text: menoSerie(s.cislo) }))} seria={seria.cislo} vyber={(n) => { vybrana = n; chybaSerie = '' }} diely={seria.diely.map(diel)} stav={stavSerie} obraz={ukazka}
      hraj={(d) => hrajDiel(d.id)} oznac={(d) => znacky.prepni(dielZ(d.id), 'pozrete')}
      vsetky={seria.diely.some((d) => !dielZnacka(d)) ? () => znacky.prepni({ kluc: seria.kluc, pozrete: false }, 'pozrete') : undefined} />
  {/if}
  {#if herci.length || ludia.length}<Tvorcovia {herci} {ludia} />{/if}
  {#if !serial && p?.verzie.length}
    <Verzie verzie={p.verzie.map((x) => ({ id: x.id, nazov: x.nazov, udaj: [x.kvalita, x.bajtov && velkost(x.bajtov / 1e9), x.subor].filter(Boolean).join(' · '), zvuk: x.zvuk.map((z) => [velke(z.meno), z.podrobnosti.split(' · ')[0]].join(' ')).join(', '), titulky: [...new Set(x.titulky.map((z) => velke(z.meno)))].join(', '), ide: x.dostupna && !t.zamknute }))} hraj={(x) => hrajFilm({}, x.id)} />
  {/if}
  {#if p?.podobne.length}<section><h2>Podobné</h2><div class="rad">{#each p.podobne as x (x.kluc)}<KnKarta t={x} sirka={150} otvor={() => otvor(x)} />{/each}</div></section>{/if}
</DetailTitulu>

<style>
  .siroky { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; transform: scale(1.34); transform-origin: 0 58%; animation: nabehni 0.5s; } @keyframes nabehni { from { opacity: 0; } }
  .rozmazany { position: absolute; inset: -60px; width: calc(100% + 120px); height: calc(100% + 120px); object-fit: cover; filter: blur(34px) saturate(1.15); opacity: 0.6; }
  .bezi { color: var(--text-2); animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
  .cislo { position: absolute; inset: 0; display: grid; place-items: center; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); color: #fff; font: 820 26px var(--pismo-titul); }
  .volby { display: flex; gap: 8px; flex-wrap: wrap; } .tl:disabled { opacity: 0.45; cursor: default; }
</style>
