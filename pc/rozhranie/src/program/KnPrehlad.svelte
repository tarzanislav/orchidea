<script lang="ts">
  /* Prehľad Kinovny. Klik na rozpozerané hneď hrá, klik na plagát otvorí podrobnosti. */
  import PrehladKn from '../komponenty/kinovna/PrehladKn.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import { trvanie } from '../lib/slovnik'
  import { hrajKn, kn, obrazky, titulKn } from './kn.svelte'
  import KnKarta from './KnKarta.svelte'
  import KnStranka from './KnStranka.svelte'
  import { prehlad } from './knStrany.svelte'
  import type { KnTitul } from './most'
  import { app, chod, odtien } from './stav.svelte'
  /* V riadku Pokračovať je najviac toľko kariet, aby ostatné riadky neostali hlboko pod ním; všetko je v Rozpozeraných. */
  const NAJVIAC = 10
  const u = $derived(prehlad.u && { ...prehlad.u, pokracovat: prehlad.u.pokracovat.slice(0, NAJVIAC) })
  const RADY = { filmy: 'knfilmy', serialy: 'knserialy', chcem: 'knchcem' } as const
  const rady = $derived(Object.fromEntries(Object.entries(RADY).map(([id, kam]) => [id, { pocet: u?.[id as keyof typeof RADY].length ?? 0, vsetko: () => chod(kam) }])))
  const vidno = $derived(new Set(prehlad.riadky.filter((r) => r.vidno).map((r) => r.id)))
  /* Obrázok na šírku, a keď ho titul nemá, jeho plagát. */
  const kluce = $derived(u ? { siroky: (['pokracovat', 'dalsie'] as const).filter((r) => vidno.has(r)).flatMap((r) => u[r]).filter((t) => t.siroky).map((t) => t.kluc), plagat: [...(['pokracovat', 'dalsie'] as const).filter((r) => vidno.has(r)).flatMap((r) => u[r]).filter((t) => !t.siroky), ...(Object.keys(RADY) as (keyof typeof RADY)[]).filter((r) => vidno.has(r)).flatMap((r) => u[r])].filter((t) => t.plagat || t.serial).map((t) => titulKn(t).kluc) } : null)
  $effect(() => { if (kluce && !app.titul) obrazky.ukaz(kluce) })
  const zostava = (t: KnTitul) => (t.zostava_min ? `zostáva ${trvanie(t.zostava_min)}` : '')
  const miesto = (t: KnTitul) => (t.seria !== null && t.diel !== null ? `${t.seria ? `${t.seria}. séria` : 'Špeciály'}, ${t.diel}. diel` : '')
  const karta = (t: KnTitul, dalsi: boolean) => ({ id: t.kluc, nazov: t.nazov, pod: dalsi ? (t.podnazov?.replace(' · ', ': ') ?? miesto(t)) : [miesto(t), zostava(t)].filter(Boolean).join(', '), podiel: t.rozpozerane ?? 0 })
  const nic = $derived(!!u && !u.pokracovat.length && !u.dalsie.length && !u.filmy.length && !u.serialy.length)
</script>

{#snippet obraz(kde: 'pokracovat' | 'dalsie', i: number)}{@const t = u![kde][i]!}{@const o = obrazky.daj('siroky', t.kluc) ?? obrazky.daj('plagat', titulKn(t).kluc)}{#if o}<img src={o} alt="" />{:else}<i class="bez" style:--h={odtien(t.nazov)}></i>{/if}{/snippet}

<KnStranka s={prehlad}>{#snippet children(strana, otvor)}
  {#snippet titul(id: string, i: number)}{@const t = u![id as keyof typeof RADY][i]!}<KnKarta {t} sirka={168} prelet={strana.prelet === t.kluc} otvor={() => otvor(t)} />{/snippet}
  {#snippet stav()}
    {#if u?.chyba}<p class="zle" role="alert">{u.chyba} <button class="odkaz" onclick={() => prehlad.nacitaj(true)}>Skúsiť znova</button></p>
    {:else if !u || (nic && (u.nacitava || kn.stav?.nacitava))}<PrazdneMiesto ikona="film" kresba="nacitavam-program" nadpis="Načítavam knižnicu …" caka text={kn.stav && kn.stav.filmov + kn.stav.serialov ? `Zatiaľ ${(kn.stav.filmov + kn.stav.serialov).toLocaleString('sk')} titulov.` : ''} />
    {:else if nic}<PrazdneMiesto ikona="film" kresba="prazdny-stol" nadpis="Kinovna je prázdna" text="Keď do nej na serveri niečo pribudne, nájdeš to tu." />{/if}
  {/snippet}
  <PrehladKn riadky={prehlad.riadky} usporiadaj={prehlad.usporiadaj} pokracovat={u?.pokracovat.map((t) => karta(t, false)) ?? []} dalsie={u?.dalsie.map((t) => karta(t, true)) ?? []} {rady} {obraz} {titul} {stav}
    hraj={(kde, i) => { const t = u![kde][i]!; if (!hrajKn(t)) otvor(t) }} />
{/snippet}</KnStranka>

<style>
  .bez { position: absolute; inset: 0; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); }
  .zle { margin: 0 0 18px; color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
</style>
