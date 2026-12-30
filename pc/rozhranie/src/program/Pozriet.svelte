<script lang="ts">
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import PlochaStanice from '../komponenty/program/PlochaStanice.svelte'
  import PozrietTv, { type PolozkaPozriet } from '../komponenty/program/PozrietTv.svelte'
  import { trvanie } from '../lib/slovnik'
  import { hrajRelaciu, hrajStanicu } from './hra.svelte'
  import { prikaz, type PozrietRelacia } from './most'
  import { pozriet } from './mojeUdaje.svelte'
  import { app, chod, kedy, obnov, oznam } from './stav.svelte'
  import { cas, mapaStanic, stanicaTv } from './tv.svelte'
  /* Na zhliadnutie: stránka je tá istá ako v návrhu, tu dostane skutočné relácie. */
  const mapa = mapaStanic()
  const dlzka = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
  $effect(() => {
    if (!Number.isFinite(pozriet.zmena)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(5, pozriet.zmena - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  $effect(() => { const c = setInterval(() => (pozriet.posun += 30), 30000); return () => clearInterval(c) })
  const tato = (x: PozrietRelacia) => (p: { od: number | null; stanica: string | null }) => p.od === x.od && p.stanica === x.nazov_stanice
  async function urob(meno: string, x: PozrietRelacia, v: Record<string, unknown>, sprava: string) {
    let chyba = ''
    try { await prikaz(meno, { stanica: x.stanica, od: x.od, ...v }) } catch (e) { chyba = (e as Error).message }
    await obnov()
    oznam(chyba || `${x.nazov}: ${sprava}`)
  }
  const POZNAMKA: Record<PozrietRelacia['kedy'], (x: PozrietRelacia) => PolozkaPozriet['poznamka']> = {
    bude: (x) => (x.od - pozriet.teraz < 86400 ? { ikona: 'program', text: `Začne o ${dlzka(x.od - pozriet.teraz)}` } : undefined),
    bezi: () => undefined, archiv: () => undefined, bolo: () => undefined,
  }
  function polozka(x: PozrietRelacia): PolozkaPozriet {
    const s = app.stahovanie, uloha = s?.ulohy.find((u) => tato(x)(u.polozka)), je = !!s?.navrh.some((p) => tato(x)(p.polozka)) || !!s?.cakajuce.some(tato(x))
    return {
      id: `${x.stanica}|${x.od}`, s: mapa.podla.get(x.stanica) ?? stanicaTv({ kluc: x.stanica, meno: x.nazov_stanice ?? 'Stanica', archiv: 0, kategoria: null }, mapa.kategorie),
      nazov: [x.nazov, x.podnazov].filter(Boolean).join(', '), riadok: [x.nazov_stanice, `${kedy(x.od).replace(/\S+$/, '')}${cas(x.od)} – ${cas(x.do)}`, x.kedy === 'bezi' ? `beží, zostáva ${dlzka(x.do - pozriet.teraz)}` : dlzka(x.do - x.od)].filter(Boolean).join(' · '), poznamka: POZNAMKA[x.kedy](x),
      /* Čo beží na stanici s archívom, začne sa od začiatku; bez archívu naživo. */
      prehraj: x.kedy === 'archiv' || (x.kedy === 'bezi' && x.archiv) ? () => hrajRelaciu(x.stanica, x.od, x.do) : x.kedy === 'bezi' ? () => hrajStanicu({ id: x.stanica }) : undefined,
      stiahnut: { je, neda: uloha ? (uloha.stav === 'hotova' ? 'Už je stiahnutá' : 'Už sa sťahuje') : je ? undefined : x.kedy === 'bolo' ? 'V archíve už nie je' : x.archiv ? undefined : 'Stanica nemá archív', urob: () => void urob('relacia', x, { urob: 'klik' }, je ? 'odobraté' : x.do > pozriet.teraz ? 'stiahne sa po odvysielaní' : 'pridané do Na stiahnutie') },
      odober: () => void urob('zhliadnut', x, { ano: false }, 'odobraté z Na zhliadnutie'),
    }
  }
  const SKUPINY: [string, PozrietRelacia['kedy'][]][] = [['Prehrať môžeš hneď', ['bezi', 'archiv']], ['Ešte len príde', ['bude']], ['Už sa nedá získať', ['bolo']]]
  const skupiny = $derived(SKUPINY.map(([nadpis, k]) => ({ nadpis, polozky: (pozriet.polozky ?? []).filter((x) => k.includes(x.kedy)).map(polozka) })))
</script>

{#snippet obraz(p: PolozkaPozriet)}<PlochaStanice s={p.s} v={40} />{/snippet}
{#snippet prazdne()}{#if pozriet.polozky}<PrazdneMiesto ikona="oko" kresba="po-skonceni-vysielania" nadpis="Zatiaľ tu nič nie je" text="V TV programe zapni hore Na zhliadnutie a poklikaj relácie, ktoré chceš vidieť."><button class="tl hlavne" onclick={() => chod('program')}>Otvoriť TV program</button></PrazdneMiesto>{/if}{/snippet}

<PozrietTv {skupiny} pridaj={() => chod('program')} {obraz} {prazdne} />
