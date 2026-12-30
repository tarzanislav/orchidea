<script lang="ts">
  /* Podrobnosti filmu alebo seriálu. Názov a plagát sú hneď zo zoznamu, ostatné donesie program. */
  import { untrack } from 'svelte'
  import DetailTitulu from '../komponenty/DetailTitulu.svelte'
  import Diely, { type Diel } from '../komponenty/Diely.svelte'
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import Tvorcovia from '../komponenty/Tvorcovia.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { hra, kdePokracovat } from './hra.svelte'
  import { prikaz, type VodDetail, type VodDiel, type VodPodrobne, type VodPozadie, type VodTitul } from './most'
  import { app, chod, oznam, urob } from './stav.svelte'
  import { plagaty, vod } from './vod.svelte'
  let { zaklad, spat }: { zaklad: VodTitul; spat: () => void } = $props()
  let p = $state<VodPodrobne | null>(null), chyba = $state(''), vybrana = $state<number | null>(null), pozadie = $state('')
  const t = $derived<VodTitul>(p ?? zaklad)
  const serial = $derived(t.druh === 'serial')
  const minuty = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
  /* Otvorí sa séria, v ktorej človek skončil; inak prvá. */
  const seria = $derived(p?.serie.find((s) => s.cislo === vybrana) ?? p?.serie.find((s) => s.diely.some((d) => !d.pozrete)) ?? p?.serie[0])
  const serii = (n: number) => `${n} ${n === 1 ? 'séria' : n > 1 && n < 5 ? 'série' : 'sérií'}`
  const udaje = $derived([t.rok ? String(t.rok) : null, p?.dlzka_s && !serial ? minuty(p.dlzka_s) : null, serial && p?.serie.length ? serii(p.serie.length) : null, t.zaner, p?.krajina].filter(Boolean) as string[])
  const plagat = $derived(vod.plagaty[t.kluc])
  let caka = false
  async function nacitaj(znova = false) {
    chyba = ''
    try {
      const o = await prikaz<VodDetail>('vod_detail', { kluc: zaklad.kluc, znova })
      caka = o.nacitava
      if (o.nacitava) return
      p = o
      if (!p.pozadie || pozadie) return
      const q = await prikaz<VodPozadie>('vod_pozadie', { kluc: zaklad.kluc })
      pozadie = q.obrazok ?? ''
      caka = q.nacitava
    } catch (e) { chyba = (e as Error).message; caka = false }
  }
  /* Každá udalosť programu obnoví sťahovanie; podľa toho sa dopýta na to, čo ešte neprišlo. */
  $effect(() => { void app.stahovanie; untrack(() => { if (caka) void nacitaj() }) })
  const odtlacok = $derived(JSON.stringify([app.stahovanie?.navrh.map((x) => x.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav])]))
  $effect(() => { void [odtlacok, hra.zmena]; untrack(() => void nacitaj()) })
  $effect(() => { const k = [...(t.plagat ? [t.kluc] : []), ...(seria?.diely.filter((d) => d.obrazok).map((d) => d.kluc) ?? [])]; untrack(() => void plagaty(k)) })
  async function oznac(kluc: string, co: 'pozrete' | 'oblubene' | 'chcem', ano: boolean) { await urob('vod_oznac', { kluc, co, ano }); await nacitaj() }
  async function stiahni(kluc: string, ano: boolean, meno: string) { await urob('vod_stiahni', { kluc, ano }); oznam(ano ? `${meno}: pridané do Na stiahnutie` : `${meno}: odobraté`) }
  const stavDielu = (d: VodDiel) => (d.stav === 'front' ? 'na stiahnutie' : d.stav === 'uloha' ? (d.popis ?? 'sťahuje sa') : d.stiahnute ? 'stiahnuté' : '')
  const diel = (d: VodDiel): Diel => ({ id: d.kluc, cislo: d.cislo, nazov: d.nazov ?? 'diel', udaj: [d.dlzka_s ? minuty(d.dlzka_s) : '', d.rozpozerane ? 'rozpozerané' : '', stavDielu(d)].filter(Boolean).join(', '), opis: d.opis, podiel: d.rozpozerane ?? 0, pozrete: d.pozrete, stiahnut: d.stav === 'front' ? 'caka' : d.stav === 'uloha' ? 'nie' : 'da' })
  const kde = $derived(serial && p ? kdePokracovat(p.serie) : null)
  const hrajDiel = (kluc: string, odZaciatku = false) => hra.pust({ druh: 'diel', kluc }, { nazov: t.nazov, ...(odZaciatku ? { od_ms: 0 } : {}) })
  const zaciatok = $derived(!!kde && !kde.d.rozpozerane && !p?.serie.some((s) => s.diely.some((d) => d.pozrete)))
  const menoSerie = (n: number) => (n ? `${n}. séria` : 'Špeciály')
  const ide = $derived(!!seria?.diely.some((d) => d.stav === 'nic' && !d.stiahnute))
  const seriu = () => stiahni(seria!.kluc, true, `${t.nazov}, ${menoSerie(seria!.cislo).toLowerCase()}`)
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !app.velky && !e.defaultPrevented) spat() }} onmouseup={(e) => { if (e.button === 3 && !app.velky && !e.defaultPrevented) { e.preventDefault(); spat() } }} />

{#snippet obraz()}{#if pozadie}<img class="siroky" src={pozadie} alt="" />{:else if plagat}<img class="rozmazany" src={plagat} alt="" />{/if}{/snippet}
{#snippet popis()}{#if chyba && !p}<p class="zle">{chyba} <button class="odkaz" onclick={() => nacitaj(true)}>Skúsiť znova</button></p>{:else if !p}<p class="bezi">Načítavam podrobnosti …</p>{:else if p.opis}{p.opis}{:else}<span class="tlmene">Opis k tomuto titulu zdroj nemá.</span>{/if}{/snippet}
{#snippet prepinac(co: 'pozrete' | 'oblubene' | 'chcem', meno: string, zapni: string, vypni: string, ikona: MenoIkony, plna: MenoIkony)}<button class="tl ikona velke" aria-pressed={t[co]} onclick={() => oznac(t.kluc, co, !t[co])} aria-label={meno} title={t[co] ? vypni : zapni}><Ikona meno={t[co] ? plna : ikona} /></button>{/snippet}
{#snippet akcie()}
  {#if serial}{#if kde}<button class="tl hlavne velke" onclick={() => hrajDiel(kde.d.kluc)}><Ikona meno="hrat" />{zaciatok ? S.prehrat : `${S.pokracovat}, ${kde.seria ? `${kde.seria}. séria, ` : ''}${kde.d.cislo}. diel`}</button>{/if}
    {#if kde?.d.rozpozerane}<button class="tl velke" onclick={() => hrajDiel(kde.d.kluc, true)}>{S.odZaciatku}</button>{/if}
  {:else}<button class="tl hlavne velke" onclick={() => hra.pust({ druh: 'film', kluc: t.kluc }, { nazov: t.nazov })}><Ikona meno="hrat" />{!t.rozpozerane ? S.prehrat : p?.dlzka_s ? `${S.pokracovat}, zostáva ${minuty(p.dlzka_s * (1 - t.rozpozerane))}` : S.pokracovat}</button>
    {#if t.rozpozerane}<button class="tl velke" onclick={() => hra.pust({ druh: 'film', kluc: t.kluc }, { nazov: t.nazov, od_ms: 0 })}>{S.odZaciatku}</button>{/if}{/if}
  {#if serial}{#if seria}<button class="tl velke" disabled={!ide} onclick={seriu}><Ikona meno="stiahnut" />Stiahnuť, {menoSerie(seria.cislo).toLowerCase()}</button>{/if}
  {:else if t.stav === 'uloha'}<button class="tl velke" onclick={() => chod('stahovanie')}><Ikona meno="stiahnut" />{t.popis ?? 'Sťahuje sa'}</button>
  {:else}<button class="tl velke" onclick={() => stiahni(t.kluc, t.stav === 'nic', t.nazov)}><Ikona meno={t.stav === 'front' ? 'x' : 'stiahnut'} />{t.stav === 'front' ? 'Odobrať z Na stiahnutie' : t.stiahnute ? 'Stiahnuť znova' : 'Stiahnuť'}</button>{/if}
  {@render prepinac('pozrete', 'Pozreté', 'Označiť ako pozreté', 'Označiť ako nepozreté', 'oko', 'fajka')}
  {@render prepinac('oblubene', 'Obľúbené', 'Pridať k obľúbeným', 'Odobrať z obľúbených', 'hviezda', 'plna')}
  {@render prepinac('chcem', 'Chcem vidieť', 'Pridať do Chcem vidieť', 'Odobrať z Chcem vidieť', 'zalozka', 'zalozkaplna')}
{/snippet}
{#snippet volby()}<p class="male tlmene">Zvuk a titulky vyberá program sám, zmeníš ich pri prehrávaní alebo v Na stiahnutie.</p>{/snippet}
{#snippet ukazka(d: Diel)}{#if vod.plagaty[d.id]}<img src={vod.plagaty[d.id]} alt="" />{:else}<span class="cislo cisla">{d.cislo}</span>{/if}{/snippet}

<DetailTitulu {obraz} plagat={pozadie || p?.pozadie !== false ? undefined : plagat} prelet {spat} nazov={t.nazov} povodny={p?.povodny} hodnotenie={t.hodnotenie} {udaje} {popis} {akcie} {volby}>
  {#if serial && p && !p.serie.length}<p class="tlmene">Zdroj k tomuto seriálu nemá žiadne diely.</p>{/if}
  {#if serial && seria}
    <Diely serie={p!.serie.map((s) => ({ id: s.cislo, text: menoSerie(s.cislo) }))} seria={seria.cislo} vyber={(n) => (vybrana = n)} diely={seria.diely.map(diel)} obraz={ukazka} hraj={(d) => hrajDiel(d.id)}
      stiahni={(d) => stiahni(d.id, d.stiahnut !== 'caka', `${d.cislo}. diel`)} oznac={(d) => oznac(d.id, 'pozrete', !d.pozrete)}
      vsetko={{ ide, urob: seriu }}
      vsetky={() => oznac(seria.kluc, 'pozrete', true)} />
  {/if}
  {#if p && (p.rezia || p.herci.length)}<Tvorcovia herci={p.herci.slice(0, 12).map((meno) => ({ meno }))} ludia={p.rezia ? [['Réžia', p.rezia]] : []} />{/if}
</DetailTitulu>

<style>
  .siroky { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; transform: scale(1.34); transform-origin: 0 58%; animation: nabehni 0.5s; } @keyframes nabehni { from { opacity: 0; } }
  .rozmazany { position: absolute; inset: -60px; width: calc(100% + 120px); height: calc(100% + 120px); object-fit: cover; filter: blur(34px) saturate(1.15); opacity: 0.6; }
  .bezi { color: var(--text-2); animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
  .cislo { position: absolute; inset: 0; display: grid; place-items: center; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); color: #fff; font: 820 26px var(--pismo-titul); }
  .tl:disabled { opacity: 0.45; cursor: default; }
</style>
