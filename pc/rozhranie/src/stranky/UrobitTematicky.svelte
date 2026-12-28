<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { app, oznam, platneZoznamy } from '../lib/stav.svelte'
  import { SVIATKY, denMesiac, obdobieText, plati, rozsah, type Obdobie, type Tematicky } from '../lib/tematicke'
  import { poctom, titul } from '../lib/udaje'
  /** Zoznam z Mojich zoznamov sa stane tematickým: nadpis, kedy sa ukazuje a pre koho. Uverejnenie má navyše kontrolu. */
  let { z, je, zavri }: { z: { nazov: string; tituly: string[] }; je?: Tematicky; zavri: () => void } = $props()
  const MESIACE = ['január', 'február', 'marec', 'apríl', 'máj', 'jún', 'júl', 'august', 'september', 'október', 'november', 'december']
  // svelte-ignore state_referenced_locally – formulár sa otvára vždy nanovo
  const bolo = je
  // svelte-ignore state_referenced_locally
  let nazov = $state(bolo?.nazov ?? z.nazov), cs = $state(bolo?.cs ?? ''), en = $state(bolo?.en ?? '')
  let druh = $state<Obdobie['druh']>(bolo?.kedy.druh ?? 'stale')
  let sviatok = $state(bolo?.kedy.druh === 'sviatok' ? bolo.kedy.co : 'vianoce')
  let od = $state(bolo?.kedy.druh === 'dni' ? bolo.kedy.od : 1227), po = $state(bolo?.kedy.druh === 'dni' ? bolo.kedy.do : 102)
  let pre = $state<'mna' | 'vsetci'>(bolo?.pre ?? 'mna')
  const kedy = $derived<Obdobie>(druh === 'dni' ? { druh, od, do: po } : druh === 'sviatok' ? { druh, co: sviatok } : { druh: 'stale' })
  const n = $derived(nazov.trim())
  const chyba = $derived(!n ? 'Napíš nadpis.' : app.tematicke.some((t) => t.id !== bolo?.id && t.nazov.toLowerCase() === n.toLowerCase()) ? 'Taký tematický zoznam už je, zvoľ iný nadpis.' : '')
  const veta = $derived.by(() => {
    const x = rozsah(kedy)
    return !x ? 'Bude v ponuke po celý rok.' : plati(kedy) ? `V ponuke bude hneď a zmizne po ${denMesiac(x[1])}` : `V ponuke sa ukáže ${denMesiac(x[0])} a zmizne po ${denMesiac(x[1])}`
  })
  const susedia = $derived(platneZoznamy().filter((t) => t.id !== bolo?.id).map((t) => t.nazov))
  const kde = $derived(susedia.length - ['Zlatý fond CZ/SK', 'Rozprávky'].filter((x) => susedia.includes(x)).length)
  const dni = (m: number) => new Date(2028, m, 0).getDate()
  const uprav = (md: number, den: number, m: number) => { const x = Number.isFinite(den) ? den : md % 100; return m * 100 + Math.min(dni(m), Math.max(1, x)) }
  function uloz() {
    const t: Tematicky = { id: bolo?.id ?? `moj-${Date.now()}`, nazov: n, kedy, z: z.nazov, pre, ikona: 'zoznam', ...(pre === 'vsetci' ? { cs: cs.trim(), en: en.trim(), uverejnene: [...z.tituly] } : {}) }
    app.tematicke = bolo ? app.tematicke.map((x) => (x.id === bolo.id ? t : x)) : [...app.tematicke, t]
    oznam(pre === 'vsetci' ? `${n}: uverejnené pre všetkých` : `${n}: tematický zoznam je hotový`)
    zavri()
  }
  function dalej(e: Event) { e.preventDefault(); if (chyba) return; if (pre === 'vsetci') app.robim = 'kontrola'; else uloz() }
</script>

{#snippet datum(popis: string, md: number, zmen: (x: number) => void)}
  <div class="datum"><span>{popis}</span><label class="pole den"><input type="number" min="1" max={dni(Math.floor(md / 100))} value={md % 100} aria-label={`${popis}, deň`} onchange={(e) => { const x = uprav(md, e.currentTarget.valueAsNumber, Math.floor(md / 100)); zmen(x); e.currentTarget.value = String(x % 100) }} /></label>
    <Vyber nazov={`${popis}, mesiac`} popis={false} moznosti={MESIACE.map((m, i) => ({ id: String(i + 1), text: m }))} vybrane={[String(Math.floor(md / 100))]} zmen={(v) => zmen(uprav(md, md % 100, +v[0]!))} /></div>
{/snippet}

{#if app.robim === 'kontrola'}
  <button class="tl spat" onclick={() => (app.robim = 'udaje')}><Ikona meno="vlavo" v={18} />Späť na úpravy</button>
  <h1>Uverejniť {n}?</h1>
  <div class="verejne"><Ikona meno="svet" v={26} /><div><b>Zoznam bude verejný. Je v ňom {poctom(z.tituly.length)}.</b><p>Uvidia ho všetci používatelia ORCHIDEY vo Windows, v Androide aj v ORCHIDEI OS. {plati(kedy) ? 'K ostatným príde do jedného dňa.' : veta + '.'}</p></div></div>
  <div class="co">
    <section><h3>Uverejní sa</h3><ul><li>nadpis a obdobie ({obdobieText(kedy)})</li><li>názov, rok a druh každého titulu</li><li>čísla titulov z databáz TMDB a IMDb</li></ul></section>
    <section><h3>Nikdy sa neuverejní</h3><ul><li>adresa servera a účet</li><li>čo si videl a hodnotil</li><li>ostatné tituly z tvojej knižnice</li></ul></section>
  </div>
  <h2>Tituly v zozname</h2><p class="tlmene pod">Každý uvidí len tie, ktoré má vo svojej Kinovni.</p>
  <div class="mriezka">{#each z.tituly as id (id)}<Plagat t={titul(id)} />{/each}</div>
  <div class="spodok"><button class="tl hlavne velke" onclick={uloz}>Uverejniť pre všetkých</button><button class="tl velke" onclick={() => { pre = 'mna'; uloz() }}>Nechať len pre mňa</button></div>
{:else}
  <button class="tl spat" onclick={zavri}><Ikona meno="vlavo" v={18} />{z.nazov}</button>
  <h1>{bolo ? 'Upraviť tematický zoznam' : 'Urobiť tematický zoznam'}</h1>
  <p class="tlmene pod">Zoznam {z.nazov} ostane aj v Mojich zoznamoch. Keď v ňom niečo pridáš alebo uberieš, zmení sa aj tematický{pre === 'vsetci' ? ', ostatní zmenu uvidia, až keď ju uverejníš' : ''}.</p>
  <div class="dva">
    <form onsubmit={dalej}>
      <fieldset><legend>Nadpis v ponuke</legend>
        <label class="pole sir"><input id="tem-nazov" bind:value={nazov} maxlength="40" aria-label="Nadpis v ponuke" aria-describedby="tem-chyba" /></label>{#if chyba}<p class="chyba" id="tem-chyba">{chyba}</p>{/if}
      </fieldset>
      <fieldset><legend>Kedy sa má ukazovať</legend>
        <div class="segment sir" role="group" aria-label="Kedy sa má ukazovať">{#each [['stale', 'Stále'], ['dni', 'Od – do'], ['sviatok', 'Sviatok či obdobie']] as const as [k, t] (k)}<button type="button" aria-pressed={druh === k} onclick={() => (druh = k)}>{t}</button>{/each}</div>
        {#if druh === 'dni'}<div class="riadok">{@render datum('Od', od, (x) => (od = x))}{@render datum('Do', po, (x) => (po = x))}</div>
        {:else if druh === 'sviatok'}<div class="riadok"><Vyber nazov="Sviatok alebo ročné obdobie" popis={false} moznosti={Object.entries(SVIATKY).map(([id, s]) => ({ id, text: s.nazov, pod: obdobieText({ druh: 'sviatok', co: id }) }))} vybrane={[sviatok]} zmen={(v) => (sviatok = v[0]!)} /></div>{/if}
        <p class="veta">{veta}{druh === 'dni' ? ' Opakuje sa každý rok.' : ''}</p>
      </fieldset>
      {#if app.vlastnik}<fieldset><legend>Pre koho</legend>
        <div class="pre">{#each [['mna', 'osoba', 'Len pre mňa', 'Uvidíš ho len ty. Ide aj do zálohy nastavení.'], ['vsetci', 'svet', 'Pre všetkých', 'Vo Windows, v Androide aj v ORCHIDEI OS.']] as const as [k, i, t, o] (k)}<label class:je={pre === k}><input type="radio" name="tem-pre" value={k} checked={pre === k} onchange={() => (pre = k)} /><Ikona meno={i} v={22} /><span><b>{t}</b><small>{o}</small></span></label>{/each}</div>
        {#if pre === 'vsetci'}<div class="riadok preklady"><label><span>Nadpis po česky</span><span class="pole"><input id="tem-cs" bind:value={cs} maxlength="40" placeholder={n} /></span></label><label><span>Nadpis po anglicky</span><span class="pole"><input id="tem-en" bind:value={en} maxlength="40" placeholder={n} /></span></label></div>{/if}
      </fieldset>{/if}
      <div class="spodok"><button class="tl hlavne velke" disabled={!!chyba || !z.tituly.length}>{pre === 'vsetci' ? 'Skontrolovať a uverejniť' : 'Uložiť'}</button><button type="button" class="tl velke" onclick={zavri}>Späť bez uloženia</button></div>
    </form>
    <aside aria-label="Ukážka ponuky"><h3>Takto to bude v ponuke</h3>
      <div class="ukazka" class:mimo={!plati(kedy)}><small>Tematické zoznamy</small>{#each susedia.slice(0, kde) as s (s)}<span>{s}</span>{/each}<span class="nas"><Ikona meno="zoznam" v={18} />{n || 'Nadpis'}<em class="cisla">{z.tituly.length}</em></span>{#each susedia.slice(kde) as s (s)}<span>{s}</span>{/each}</div>
      {#if !plati(kedy)}<p class="male tlmene">Dnes by v ponuke ešte nebol.</p>{/if}
    </aside>
  </div>
{/if}

<style>
  .spat { margin-bottom: 16px; } h1 { margin-bottom: 6px; } .pod { max-width: 66ch; margin-bottom: 20px; }
  .dva { display: grid; grid-template-columns: minmax(0, 620px) minmax(220px, 290px); align-items: start; gap: 20px; } form, aside { padding: 20px 22px; border-radius: 18px; background: var(--plocha); }
  fieldset { min-width: 0; margin: 0 0 24px; padding: 0; border: 0; } legend { margin-bottom: 9px; padding: 0; font: 750 16px var(--pismo-titul); } .sir { width: 100%; } .pole { background: var(--plocha-2); }
  .segment button { flex: 1; } .riadok { display: flex; flex-wrap: wrap; gap: 12px 22px; margin-top: 12px; } .datum { display: flex; align-items: center; gap: 8px; font-weight: 600; } .den { width: 72px; }
  .veta { margin-top: 10px; color: var(--text-2); font-size: 14.5px; } .chyba { margin-top: 8px; color: var(--zle, var(--akcent-text)); font-weight: 600; font-size: 14px; }
  .pre { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; } .pre label { display: flex; align-items: flex-start; gap: 12px; padding: 13px 14px; border-radius: 13px; box-shadow: inset 0 0 0 1px var(--ciara-2); cursor: pointer; } .pre label:hover { background: var(--plocha-2); } .pre .je { box-shadow: inset 0 0 0 2px var(--akcent); } .pre input { position: absolute; opacity: 0; } .pre label:focus-within { outline: 2px solid var(--akcent); outline-offset: 2px; } b, small { display: block; } .pre b { font-weight: 700; } .pre small { font-size: 13.5px; color: var(--text-2); }
  .preklady label { flex: 1; min-width: 180px; display: grid; gap: 6px; font-weight: 600; font-size: 14px; } .preklady .pole { width: 100%; }
  .spodok { display: flex; flex-wrap: wrap; gap: 10px; } form .spodok { padding-top: 18px; border-top: 1px solid var(--ciara); }
  aside h3 { margin-bottom: 12px; font: 750 15px var(--pismo-titul); } .ukazka { padding: 10px 8px; border-radius: 13px; background: var(--panel); box-shadow: 0 0 0 1px var(--ciara); } .ukazka > * { display: flex; align-items: center; gap: 10px; min-height: 34px; padding: 5px 10px; border-radius: 9px; } .ukazka small { font-size: 13px; color: var(--text-3); } .ukazka span { font-weight: 600; font-size: 14.5px; color: var(--text-2); } .ukazka .nas { background: var(--akcent-jemny); color: var(--akcent-text); } em { margin-left: auto; font-style: normal; font-size: 13px; } .mimo .nas { background: none; box-shadow: inset 0 0 0 1.5px var(--ciara-2); color: var(--text-2); } aside .male { margin-top: 9px; }
  .verejne { display: flex; gap: 16px; max-width: 760px; margin: 14px 0; padding: 18px 20px; border-radius: 16px; background: var(--akcent-jemny); color: var(--akcent-text); } .verejne b { font: 750 18px/1.3 var(--pismo-titul); } .verejne p { margin-top: 4px; color: var(--text); }
  .co { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; max-width: 760px; margin-bottom: 26px; } .co section { padding: 16px 20px; border-radius: 16px; background: var(--plocha); } .co h3 { margin-bottom: 8px; font: 750 15.5px var(--pismo-titul); } .co ul { display: grid; gap: 5px; padding-left: 18px; list-style: disc; } h2 { margin-bottom: 2px; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); gap: 20px 16px; max-width: 760px; margin-bottom: 24px; }
  @media (max-width: 1060px) { .dva { grid-template-columns: 1fr; } } @media (max-width: 640px) { .pre, .co { grid-template-columns: 1fr; } .segment { flex-wrap: wrap; } }
</style>
