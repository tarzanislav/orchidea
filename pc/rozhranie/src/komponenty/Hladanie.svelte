<script lang="ts">
  import { app, chod, hraj, hrajAlbum, hrajRadio, otvor } from '../lib/stav.svelte'
  import { otvorAlbum } from '../lib/lyra'
  import { TERAZ, albumy, cas, radia, skladby, stanice, teraz, tituly } from '../lib/udaje'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  import type { Paleta, Scena } from '../lib/scena'
  let q = $state('')
  let vyb = $state(0)
  const cisty = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
  interface V { skup: string; nazov: string; pod: string; ikona: MenoIkony; scena?: Scena; paleta?: Paleta; akcia: () => void }
  const vsetko: V[] = [
    ...tituly.map((t) => ({ skup: t.druh === 'film' ? 'Filmy' : 'Seriály', nazov: t.nazov, pod: `${t.rok} · ${t.zaner.join(', ')} · ${t.aj ? 'Kinovna aj IPTV' : t.zdroj}`, ikona: 'film' as const, scena: t.scena, paleta: t.paleta, akcia: () => otvor(t, true) })),
    ...stanice.map((s) => ({ skup: 'Stanice', nazov: s.nazov, pod: teraz(s) ? `Teraz: ${teraz(s)!.nazov}` : 'Bez programu', ikona: 'ziva' as const, scena: s.scena, paleta: s.paleta, akcia: () => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true) })),
    ...stanice.flatMap((s) => s.program.filter((r) => r.od > TERAZ).map((r) => ({ skup: 'V programe', nazov: r.nazov, pod: `Dnes o ${cas(r.od)} · ${s.nazov}`, ikona: 'program' as const, akcia: () => chod('program') }))),
    ...albumy.map((a) => ({ skup: 'Albumy', nazov: a.nazov, pod: a.autor, ikona: 'hudba' as const, scena: a.scena, paleta: a.paleta, akcia: () => otvorAlbum(a) })),
    ...skladby.map((x) => ({ skup: 'Skladby', nazov: x.nazov, pod: `${x.album.autor} · ${x.album.nazov}`, ikona: 'hudba' as const, scena: x.album.scena, paleta: x.album.paleta, akcia: () => hrajAlbum(x.album, x.i) })),
    ...radia.map((r) => ({ skup: 'Rádiá', nazov: r.nazov, pod: `${r.krajina}, ${r.temy.join(', ').toLowerCase()}`, ikona: 'radio' as const, akcia: () => hrajRadio(r) })),
  ]
  /* Rovnaké poradie skupín ako vo výsledkoch z ľavej ponuky. */
  const SKUPINY = ['Stanice', 'Filmy', 'Seriály', 'V programe', 'Albumy', 'Skladby', 'Rádiá']
  const najdene = $derived.by(() => {
    const h = cisty(q.trim())
    if (!h) return vsetko.filter((v) => ['Posledný maják', 'Severná linka', 'Luna Film', 'Polnočné pobrežie', 'Nočný vlak'].includes(v.nazov) && v.skup !== 'V programe')
    const v = vsetko.filter((v) => cisty(`${v.nazov} ${v.pod}`).includes(h)), n: Record<string, number> = {}
    return SKUPINY.flatMap((s) => v.filter((x) => x.skup === s)).filter((x) => (n[x.skup] = (n[x.skup] ?? 0) + 1) <= 4)
  })
  const pocet = (s: string) => vsetko.filter((v) => v.skup === s && cisty(`${v.nazov} ${v.pod}`).includes(cisty(q.trim()))).length
  function klaves(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') vyb = Math.min(vyb + 1, najdene.length - 1)
    else if (e.key === 'ArrowUp') vyb = Math.max(vyb - 1, 0)
    else if (e.key === 'Enter') najdene[vyb]?.akcia()
    else return
    e.preventDefault()
    if (e.key === 'Enter') app.hladanie = false
  }
  const zameraj = (n: HTMLInputElement) => n.focus()
</script>

<div class="clona">
  <button class="mimo" onclick={() => (app.hladanie = false)} aria-label="Zavrieť hľadanie"></button>
  <div class="okno" role="dialog" aria-label="Hľadanie" aria-modal="true">
    <label><Ikona meno="hladat" v={22} /><input id="hladaj" use:zameraj bind:value={q} oninput={() => (vyb = 0)} onkeydown={klaves} placeholder="Čo si pustíš?" autocomplete="off" aria-label="Hľadať vo všetkom" /></label>
    <div class="posuv vysledky">
      {#each najdene as v, i (v.skup + v.nazov + v.pod)}
        {#if q && v.skup !== najdene[i - 1]?.skup}<h3>{v.skup} <span class="cisla">{pocet(v.skup)}</span></h3>{/if}
        <button class:vyb={i === vyb} onclick={() => { v.akcia(); app.hladanie = false }} onmouseenter={() => (vyb = i)}>
          <span class="maly">{#if v.scena && v.paleta}<Obraz scena={v.scena} paleta={v.paleta} />{:else}<Ikona meno={v.ikona} />{/if}</span>
          <span><b class="jeden">{v.nazov}</b><small class="jeden">{v.pod}</small></span><Ikona meno={v.ikona} v={18} />
        </button>
      {:else}
        <p>Nič také tu nie je. Skús kratšie slovo alebo názov bez skloňovania.</p>
      {/each}
    </div>
    <div class="pata male"><span><kbd>↑</kbd> <kbd>↓</kbd> vybrať</span><span><kbd>Enter</kbd> otvoriť</span><span><kbd>Esc</kbd> zavrieť</span></div>
  </div>
</div>

<style>
  .clona { position: fixed; inset: 0; z-index: 50; display: grid; justify-items: center; align-items: start; padding: 9vh 16px 16px; }
  .mimo { position: absolute; inset: 0; background: oklch(10% 0.03 256 / 0.6); }
  .okno { position: relative; width: min(660px, 100%); max-height: 76vh; display: flex; flex-direction: column; border-radius: var(--r-velky); background: var(--panel); box-shadow: var(--tien), inset 0 0 0 1px var(--ciara); overflow: hidden; animation: dnu 0.18s var(--plynule); }
  @keyframes dnu { from { opacity: 0; transform: scale(0.98) translateY(-6px); } }
  label { display: flex; align-items: center; gap: 14px; padding: 0 20px; color: var(--text-3); border-bottom: 1px solid var(--ciara); }
  input { flex: 1; height: 62px; border: 0; background: none; color: var(--text); font: 600 20px var(--pismo-titul); }
  input:focus-visible { outline: none; }
  input::placeholder { color: var(--text-3); font-weight: 500; }
  .vysledky { padding: 8px; }
  h3 { margin: 10px 12px 4px; font: 600 13px var(--pismo); color: var(--text-3); }
  .vysledky button { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto; gap: 13px; align-items: center; width: 100%; padding: 7px 14px 7px 8px; border-radius: 12px; color: var(--text-3); }
  .vysledky .vyb { background: var(--plocha-2); }
  .maly { position: relative; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 9px; background: var(--plocha-2); }
  b, small { display: block; } b { color: var(--text); font-weight: 650; } small { font-size: 13px; }
  p { padding: 26px 16px; color: var(--text-2); }
  .pata { display: flex; gap: 18px; padding: 11px 20px; border-top: 1px solid var(--ciara); color: var(--text-3); }
  kbd { font: 600 13px var(--pismo); padding: 1px 7px; border-radius: 6px; background: var(--plocha-2); }
</style>
