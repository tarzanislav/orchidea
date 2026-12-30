<script lang="ts">
  /* Front „Na stiahnutie“: nič sa nesťahuje, kým to človek nepovie. Sem prídu relácie označené v TV programe aj filmy a seriály. */
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import CakaKarta from '../komponenty/stiahnute/CakaKarta.svelte'
  import type { Cakajuca, StopaSuboru } from '../komponenty/stiahnute/stiahnute'
  import { trvanie } from '../lib/slovnik'
  import { nazovKrajiny } from '../vecernica/04-jadro/src/program/krajiny.ts'
  import { prikaz, type Polozka, type Stopa } from './most'
  import { app, riadok, urob, vKinovni } from './stav.svelte'
  const polozky = $derived(app.stahovanie?.navrh ?? [])
  const cakajuce = $derived(app.stahovanie?.cakajuce ?? [])
  const nedostupne = $derived(app.stahovanie?.nedostupne ?? [])
  const bezi = $derived((app.stahovanie?.ulohy ?? []).some((u) => u.stav !== 'hotova'))
  const hotovo = $derived(!bezi && !!app.stahovanie?.ulohy.some((u) => u.stav === 'hotova'))
  const spolu = $derived(polozky.reduce((a, p) => a + (p.polozka.dlzka_s ?? 0), 0))
  const navrh = (u: string, kluc?: string, v: Record<string, unknown> = {}) => void urob('navrh', { urob: u, kluc, ...v })

  let plagaty = $state.raw<Record<string, string>>({})
  /* Pýta sa pri každej zmene, kým obrázok nepríde; stiahnutý ostane na disku. */
  $effect(() => {
    const kluce = polozky.filter((p) => p.karta.plagat && !plagaty[p.kluc]).map((p) => p.kluc)
    if (kluce.length) void prikaz<Record<string, string>>('karty_obrazky', { kluce }).then((o) => { if (Object.keys(o).length) plagaty = { ...plagaty, ...o } }).catch(() => {})
  })
  function stopa(p: Polozka, s: Stopa): StopaSuboru {
    const vynechat = (text: string, tlacidlo: string, ano: boolean) => ({ text, tlacidlo, urob: () => navrh('vynechat', p.kluc, { id: s.id, ano }) })
    return { id: s.id, meno: s.meno || s.podrobnosti, oznacena: s.oznacena, neda: !s.zapisatelna, popis: s.dovod ?? (s.vynechat === 'opis' ? 'Zvukový opis sa sám neoznačuje, zmeníš to v Nastaveniach' : s.podrobnosti),
      vzdy: s.oznacena ? undefined : s.vynechat === 'da' ? vynechat('', 'Vynechávať vždy', true) : s.vynechat === 'vzdy' ? vynechat('vynecháva sa vždy', 'Zrušiť', false) : undefined }
  }
  const male = (t: string) => t.charAt(0).toLocaleLowerCase('sk') + t.slice(1)
  function karta(p: Polozka): Cakajuca {
    const k = p.karta, obraz = p.stopy.find((s) => s.druh === 'obraz')?.podrobnosti.split(' · ').slice(0, 2).join(' · ')
    const stopy = (d: Stopa['druh']) => p.stopy.filter((s) => s.druh === d).map((s) => stopa(p, s))
    return {
      id: p.kluc, nazov: p.polozka.nazov, pod: [riadok(p.polozka), obraz].filter(Boolean).join(' · '),
      udaje: [k.rok, k.krajiny.slice(0, 2).map(nazovKrajiny).join(', '), k.zanre.slice(0, 3).map(male).join(', '), k.minut ? trvanie(k.minut) : ''].filter(Boolean).join(' · '),
      hodnotenie: k.hodnotenie ? k.hodnotenie.toLocaleString('sk', { maximumFractionDigits: 1 }) : undefined, popis: k.popis ?? undefined, vKinovni: p.kinovna ? vKinovni(p.kinovna) : undefined,
      zvuk: stopy('zvuk'), titulky: stopy('titulky'),
      sprava: p.stav === 'hotovo' ? undefined : p.stav === 'zistuje' ? { text: 'Zisťujem zvuk a titulky …', bezi: true } : p.stav === 'odlozene' ? { text: 'Zvuk a titulky zistím, keď skončí sťahovanie. Bez výberu sa stiahne všetko.' }
        : { text: 'Zvuk a titulky sa nepodarilo zistiť. Stiahne sa všetko.', znova: () => navrh('znova', p.kluc) },
    }
  }
</script>

<section aria-label="Na stiahnutie">
  {#if polozky.length || cakajuce.length}
    <div class="nadpis"><h2>Na stiahnutie <span class="tlmene cisla">{polozky.length}</span></h2>{#if spolu}<span class="tlmene cisla">spolu {trvanie(Math.max(1, Math.round(spolu / 60)))}</span>{/if}<span class="volno"></span>
      {#if polozky.length}<button class="tl hlavne" onclick={() => navrh('vsetko')}><Ikona meno="stiahnut" v={18} />Stiahnuť všetko</button>{/if}</div>
    <ul>
      {#each polozky as p (p.kluc)}
        {#snippet plagat()}<img src={plagaty[p.kluc]} alt="" />{/snippet}
        <CakaKarta c={{ ...karta(p), obraz: plagaty[p.kluc] ? plagat : undefined }} stopa={(id) => navrh('stopa', p.kluc, { id, ano: !p.stopy.find((s) => s.id === id)?.oznacena })} stiahni={() => navrh('stiahnut', p.kluc)} odober={() => navrh('odobrat', p.kluc)} />
      {/each}
      {#each cakajuce as c (c.kluc)}
        <CakaKarta c={{ id: c.kluc, nazov: c.nazov, pod: riadok(c), udaje: '', zvuk: [], titulky: [], sprava: { text: 'Ešte sa nevysielala. Stiahnuť sa bude dať po skončení.' } }} stopa={() => {}} odober={() => navrh('odobrat', c.kluc)} />
      {/each}
    </ul>
  {:else if !nedostupne.length && !bezi}
    <div class="nic"><Kresba meno={hotovo ? 'vsetko-stiahnute' : 'front-prazdny'} v={190} />{#if hotovo}<p><b>Všetko je stiahnuté.</b></p>{/if}<p>{app.stav?.vod ? 'Relácie označíš v TV programe, filmy a seriály na ich kartách.' : 'Relácie označíš v TV programe.'}</p><p>Sťahovať sa začne, až keď dáš Stiahnuť.</p></div>
  {/if}
  {#if nedostupne.length}
    <h2 class="medzi">Nedajú sa stiahnuť</h2>
    <div class="nejde">{#each nedostupne as n (n.kluc)}<div><Ikona meno="pozor" v={20} /><span><b>{n.nazov}</b><small>{riadok({ nazov: n.nazov, stanica: n.stanica, od: n.od, dlzka_s: null })}</small></span><p>{n.dovod}</p><button class="tl tiche ikona" onclick={() => navrh('skryt', n.kluc)} aria-label={`Skryť ${n.nazov}`} title="Skryť"><Ikona meno="x" v={18} /></button></div>{/each}</div>
  {/if}
</section>

<style>
  .nadpis { display: flex; align-items: center; gap: 12px; padding-bottom: 12px; } .volno { flex: 1; }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(430px, 1fr)); gap: 12px; } .medzi { margin: 34px 0 12px; }
  .nejde { display: grid; gap: 6px; } .nejde > div { display: flex; align-items: center; gap: 14px; padding: 8px 10px 8px 16px; border-radius: 14px; background: var(--plocha); color: var(--zle); } .nejde span { width: 280px; color: var(--text); } .nejde p { flex: 1; color: var(--text); }
  b, small { display: block; } b { font-weight: 650; } small { font-size: 13px; color: var(--text-3); }
  .nic { display: grid; justify-items: center; gap: 6px; padding: 34px 20px; text-align: center; color: var(--text-2); } .nic b { color: var(--text); }
  @media (max-width: 700px) { ul { grid-template-columns: minmax(0, 1fr); } }
</style>
