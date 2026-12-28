<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S } from '../lib/slovnik'
  import { app, cisty, hrajTitul, otvor, oznam, titulyTematickeho, type Stranka } from '../lib/stav.svelte'
  import { otvorPonuku, prepniZoznam, zapnuty } from '../lib/ponukaZoznamu.svelte'
  import { obdobieText } from '../lib/tematicke'
  import { KATEGORIE, podrobnosti, tituly, vZdroji, type Titul } from '../lib/udaje'
  let { co }: { co: Stranka } = $props()
  type Filtre = { druh: string[]; zaner: string[]; krajina: string[]; zvuk: string[]; titulky: string[]; jazyk: string[] }
  const ZIADNE: Filtre = { druh: [], zaner: [], krajina: [], zvuk: [], titulky: [], jazyk: [] }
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
  let radenie = $state('pridane')
  let f = $state<Filtre>({ ...ZIADNE })
  let pocet = $state(10)
  let losov = $state(1)
  let sablony = $state<[string, Partial<Filtre>][]>([['Rodinný večer', { zaner: ['Rodinný'], zvuk: ['český', 'slovenský'] }], ['Krimi s českým zvukom', { zaner: ['Krimi', 'Triler'], zvuk: ['český'] }]])
  let sablona = $state('')
  let meno = $state<string | null>(null)

  const moje = $derived(tituly.filter(patri))
  const rozsah = $derived(iptv && app.kategoria[druh] !== 'Všetky' ? moje.filter(KATEGORIE[druh].find(([n]) => n === app.kategoria[druh])?.[1] ?? (() => true)) : moje)
  const jedinecne = (h: (t: Titul) => string[]) => [...new Set(moje.flatMap(h))].sort((a, b) => a.localeCompare(b, 'sk'))
  const moznosti = $derived<Record<keyof Filtre, string[]>>({ druh: ['Film', 'Seriál'], zaner: jedinecne((t) => t.zaner), krajina: jedinecne((t) => [podrobnosti(t).krajina]), zvuk: jedinecne((t) => t.zvuk.map(slovo)), titulky: ['české', 'slovenské'], jazyk: jedinecne((t) => [podrobnosti(t).jazyk]) })
  const NAZVY: [keyof Filtre, string][] = [['zaner', 'Žáner'], ['krajina', 'Krajina pôvodu'], ['zvuk', 'Jazyk zvuku'], ['titulky', 'Jazyk titulkov'], ['jazyk', 'Jazyk originálu']]
  const zvolene = $derived((Object.keys(f) as (keyof Filtre)[]).some((k) => f[k].length))
  /* V jednom filtri platí „alebo“, medzi filtrami „a zároveň“. */
  const sedi = (t: Titul) => {
    const p = podrobnosti(t), je = (v: string[], h: string[]) => !v.length || h.some((x) => v.includes(x))
    return je(f.druh, [t.druh === 'film' ? 'Film' : 'Seriál']) && je(f.zaner, t.zaner) && je(f.krajina, [p.krajina]) && je(f.zvuk, t.zvuk.map(slovo)) && je(f.titulky, t.titulky.map(slovo)) && je(f.jazyk, [p.jazyk])
  }
  const RADENIE = [{ id: 'pridane', text: 'Pridané, od najnovších' }, { id: 'pridane-', text: 'Pridané, od najstarších' }, { id: 'rok', text: 'Rok, od najnovších' }, { id: 'rok-', text: 'Rok, od najstarších' }, { id: 'nazov', text: 'Názov, A – Ž' }, { id: 'nazov-', text: 'Názov, Ž – A' }, { id: 'hodnotenie', text: 'Hodnotenie, od najlepších' }, { id: 'hodnotenie-', text: 'Hodnotenie, od najslabších' }]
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
  const zmen = (k: keyof Filtre) => (v: string[]) => { f = { ...f, [k]: v }; sablona = '' }
  function pouzi(n: string) { sablona = n; f = { ...ZIADNE, ...sablony.find((s) => s[0] === n)?.[1] } }
  function uloz() { if (meno?.trim()) { sablony = [...sablony.filter((s) => s[0] !== meno!.trim()), [meno.trim(), { ...f }]]; sablona = meno.trim(); oznam(`Filtre sú uložené ako ${sablona}`) } meno = null }
  const zameraj = (n: HTMLInputElement) => n.focus()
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

  {#if !iptv}
    <div class="filtre">
      {#if nahodny}<Vyber nazov="Druh" viac moznosti={moznosti.druh} vybrane={f.druh} zmen={zmen('druh')} />{/if}
      {#each NAZVY as [k, n] (k)}{#if moznosti[k].length > 1}<Vyber nazov={n} viac moznosti={moznosti[k]} vybrane={f[k]} zmen={zmen(k)} />{/if}{/each}
      {#if zvolene}<button class="tl tiche" onclick={() => { f = { ...ZIADNE }; sablona = '' }}><Ikona meno="x" v={16} />Vymazať filtre</button>{/if}
      <span class="volno"></span>
      {#if nahodny}<div class="krok" role="group" aria-label="Počet návrhov"><button onclick={() => (pocet = Math.max(1, pocet - 1))} aria-label="Menej">−</button><output class="cisla">{pocet} návrhov</output><button onclick={() => (pocet = Math.min(20, pocet + 1))} aria-label="Viac">+</button></div>{/if}
      {#if meno !== null}<form onsubmit={(e) => { e.preventDefault(); uloz() }}><label class="pole"><input id="meno-filtrov" use:zameraj bind:value={meno} placeholder="Názov, napríklad Nedeľa" aria-label="Názov uložených filtrov" /></label><button class="tl hlavne">Uložiť filtre</button></form>
      {:else}{#if zvolene && !sablona}<button class="tl tiche" onclick={() => (meno = '')}><Ikona meno="plus" v={16} />Uložiť filtre</button>{/if}
        <Vyber nazov="Moje filtre" vpravo moznosti={sablony.map((s) => s[0])} vybrane={sablona ? [sablona] : []} zmen={(v) => pouzi(v[0]!)} />{/if}
    </div>
  {/if}

  {#if rozpozerane.length}
    <h2>Pokračovať</h2>
    <div class="rozp">{#each rozpozerane as t (t.id)}<button onclick={() => hrajTitul(t)}><span class="ob"><Obraz scena={t.scena} paleta={t.paleta} /></span><span><b class="jeden">{t.nazov}</b><small class="jeden">{t.diel ? `${t.diel} · ` : ''}zostáva {t.zostava}</small><span class="pas"><i style:width={`${t.priebeh! * 100}%`}></i></span></span><Ikona meno="hrat" v={20} /></button>{/each}</div>
    <h2>Všetky {druh === 'film' ? 'filmy' : 'seriály'}</h2>
  {/if}
  <div class="mriezka">{#each zoznam as t, i (t.id)}<div id={pismena.length && (!i || pismeno(zoznam[i - 1]!) !== pismeno(t)) ? `p-${pismeno(t)}` : undefined}><Plagat {t} /></div>{/each}</div>
  {#if !zoznam.length}
    {#if !moje.length}<Prazdne ikona={co === 'chcem' ? 'zalozka' : 'hviezda'} kresba="prazdny-stol" nadpis="Tu zatiaľ nič nie je" text={co === 'chcem' ? 'Pri filme alebo seriáli klikni na záložku a nájdeš ho tu.' : 'Pri filme alebo seriáli klikni na hviezdičku a nájdeš ho tu.'} />
    {:else}<Prazdne ikona="filter" nadpis="Takému výberu nič nezodpovedá" text="Skús ubrať niektorý filter."><button class="tl" onclick={() => { f = { ...ZIADNE }; sablona = ''; if (iptv) app.kategoria[druh] = 'Všetky' }}>{S.vsetko}</button></Prazdne>{/if}
  {:else if nahodny}<p class="pata"><button class="tl" onclick={() => otvor(zoznam[(losov * 3) % zoznam.length]!)}>Vybrať náhodný titul</button></p>{/if}
  {#if pismena.length > 1}<nav class="pismena" aria-label="Skok na písmeno">{#each pismena as p (p)}<button onclick={() => document.getElementById(`p-${p}`)?.scrollIntoView({ block: 'start', behavior: 'smooth' })}>{p}</button>{/each}</nav>{/if}
</div>

<style>
  .hlava { margin-bottom: 14px; }
  .filtre { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 22px; } .filtre .volno { flex: 1; } form { display: flex; gap: 8px; } form .pole { width: 230px; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 26px 18px; } .mriezka > div { display: grid; scroll-margin-top: 16px; }
  .s-pismenami { padding-right: 56px; } .pismena { position: fixed; right: 12px; top: 50%; transform: translateY(-50%); display: grid; padding: 6px 4px; border-radius: 16px; background: var(--panel); box-shadow: 0 0 0 1px var(--ciara); } .pismena button { width: 28px; height: clamp(18px, 2.8vh, 24px); text-align: center; border-radius: 8px; font-size: 13px; font-weight: 700; color: var(--text-2); } .pismena button:hover { background: var(--akcent-jemny); color: var(--akcent-text); }
  h2 { margin: 0 0 12px; } .rozp + h2 { margin-top: 28px; }
  .rozp { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 12px; } .rozp button { display: grid; grid-template-columns: 112px minmax(0, 1fr) 20px; align-items: center; gap: 14px; padding: 8px 16px 8px 8px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .rozp button:hover { background: var(--plocha-2); } .ob { position: relative; aspect-ratio: 16 / 9; border-radius: 9px; } .rozp b, .rozp small { display: block; } .rozp b { color: var(--text); font-weight: 680; } .rozp small { font-size: 13px; }
  .pas { display: block; height: 4px; margin-top: 7px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 14%); } .pas i { display: block; height: 100%; background: var(--akcent-nad); }
  .krok { display: flex; align-items: center; border-radius: 11px; background: var(--plocha-2); } .krok button { width: 38px; height: 38px; font-size: 19px; font-weight: 600; text-align: center; border-radius: 11px; } .krok button:hover { background: color-mix(in oklab, var(--plocha-2), var(--text) 10%); } .krok output { min-width: 86px; text-align: center; font-weight: 600; font-size: 14px; }
  .pata { margin-top: 26px; }
  @media (max-width: 640px) { .mriezka { grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 18px 12px; } .pismena { display: none; } .s-pismenami { padding-right: 16px; } }
</style>
