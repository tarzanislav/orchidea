<script lang="ts">
  import { flip } from 'svelte/animate'
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { dniArchivu } from '../lib/slovnik'
  import { app, chod, cisty, oznam, staniceSkupiny } from '../lib/stav.svelte'
  import { skupiny, stanice, type Stanica } from '../lib/udaje'
  /** Môj program: vľavo všetky stanice, vpravo moje v poradí. Je to ten istý zoznam ako hviezdičky v Živej TV. */
  let q = $state('')
  let skupina = $state('Všetky')
  const vsetky = $derived(staniceSkupiny(skupina).filter((s) => cisty(`${s.cislo} ${s.nazov}`).includes(cisty(q))))
  const moje = $derived(staniceSkupiny('Môj program'))
  const je = (s: Stanica) => app.mojProgram.includes(s.id)
  function prepni(s: Stanica) { app.mojProgram = je(s) ? app.mojProgram.filter((x) => x !== s.id) : [...app.mojProgram, s.id] }
  const chybaju = $derived(vsetky.filter((s) => !je(s)))
  let naspat = $state.raw<string[] | null>(null)
  function pridajVsetky() { naspat = app.mojProgram; app.mojProgram = [...app.mojProgram, ...chybaju.map((s) => s.id)] }
  function vyprazdni() { naspat = app.mojProgram; app.mojProgram = []; oznam('Môj program je prázdny. Tlačidlom Vrátiť ho dostaneš späť.') }
  function posun(id: string, na: number) {
    const z = app.mojProgram.filter((x) => x !== id)
    z.splice(Math.max(0, Math.min(z.length, na)), 0, id)
    app.mojProgram = z
  }
  /* Ťahanie: riadok sa presúva hneď pri pohybe, ostatné mu uhnú. */
  const VYSKA = 58
  let tahana = $state('')
  let zoznam: HTMLElement | undefined = $state()
  function chyt(e: PointerEvent, id: string) {
    if (e.button) return
    e.preventDefault()
    tahana = id
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function tahaj(e: PointerEvent) {
    if (!tahana || !zoznam) return
    const b = zoznam.getBoundingClientRect(), na = Math.floor((e.clientY - b.top + zoznam.scrollTop) / VYSKA)
    if (e.clientY < b.top + 30) zoznam.scrollTop -= 10
    else if (e.clientY > b.bottom - 30) zoznam.scrollTop += 10
    if (na !== app.mojProgram.indexOf(tahana)) posun(tahana, na)
  }
  function klaves(e: KeyboardEvent, i: number, id: string) {
    const o = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!o) return
    e.preventDefault()
    posun(id, i + o)
    requestAnimationFrame(() => document.getElementById(`chyt-${id}`)?.focus())
  }
</script>

<div class="stranka">
  <div class="hlava"><div><h1>Zostaviť Môj program</h1><p class="tlmene">Tieto stanice sa v TV programe ukážu ako prvé, v poradí vpravo. Mení ich aj hviezdička v Živej TV.</p></div><span class="volno"></span>
    {#if naspat}<button class="tl" onclick={() => { app.mojProgram = naspat!; naspat = null }}>Vrátiť</button>{/if}<button class="tl hlavne" onclick={() => { app.skupinaProgramu = 'Môj program'; chod('program') }}><Ikona meno="fajka" v={18} />Hotovo</button></div>
  <div class="dva">
    <section><div class="zahl"><h2>Všetky stanice</h2></div>
      <div class="hladanie"><label class="pole"><Ikona meno="hladat" v={17} /><input id="hladat-do-programu" bind:value={q} placeholder="Názov alebo číslo stanice" aria-label="Hľadať stanicu" autocomplete="off" />{#if q}<button onclick={() => (q = '')} aria-label="Zmazať"><Ikona meno="x" v={16} /></button>{/if}</label>
        <Vyber nazov="Kategória" popis={false} vpravo moznosti={skupiny.filter((s) => s !== 'Môj program')} vybrane={[skupina]} zmen={(v) => (skupina = v[0]!)} /></div>
      <ul class="posuv">{#each vsetky as s (s.id)}<li><button class="riadok" class:je={je(s)} aria-pressed={je(s)} onclick={() => prepni(s)} title={je(s) ? 'Odobrať z Môjho programu' : 'Pridať na koniec'}><span class="logo" style:background={s.farba}>{s.skratka}</span><span class="t"><b class="jeden">{s.nazov}</b><small class="jeden">{s.skupina} · {s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}</small></span><span class="znak"><Ikona meno={je(s) ? 'fajka' : 'plus'} v={18} /></span></button></li>{:else}<li class="nic tlmene">Takú stanicu tu nemáš.</li>{/each}</ul>
      {#if (skupina !== 'Všetky' || q) && chybaju.length > 1}<button class="tl cely" onclick={pridajVsetky}><Ikona meno="plus" v={18} />Pridať všetkých {chybaju.length}</button>{/if}
    </section>
    <section class="moj"><div class="zahl"><h2>Môj program <span class="cisla">{moje.length}</span></h2>{#if moje.length}<button class="tl tiche" onclick={vyprazdni}>Vyprázdniť</button>{/if}</div>
      {#if moje.length}
        <ol class="posuv" bind:this={zoznam} onpointermove={tahaj} onpointerup={() => (tahana = '')} onpointercancel={() => (tahana = '')}>
          {#each moje as s, i (s.id)}
            <li class:tahana={tahana === s.id} animate:flip={{ duration: app.ano.pohyb ? 160 : 0 }} style:height={`${VYSKA}px`}>
              <button class="chyt" id={`chyt-${s.id}`} onpointerdown={(e) => chyt(e, s.id)} onkeydown={(e) => klaves(e, i, s.id)} aria-label={`${s.nazov}, ${i + 1}. v poradí. Šípkami hore a dole zmeníš poradie.`} title="Ťahaním alebo šípkami zmeníš poradie"><Ikona meno="uchop" v={20} /></button>
              <span class="cislo cisla">{i + 1}</span><span class="logo" style:background={s.farba}>{s.skratka}</span><span class="t"><b class="jeden">{s.nazov}</b><small class="jeden">{s.skupina}</small></span>
              <button class="tl tiche ikona" onclick={() => prepni(s)} aria-label={`Odobrať ${s.nazov}`} title="Odobrať"><Ikona meno="x" v={17} /></button>
            </li>
          {/each}
        </ol>
      {:else}<Prazdne ikona="program" nadpis="Zatiaľ bez staníc" text="Klikni vľavo na stanicu a pridá sa sem. Môžeš miešať stanice z rôznych kategórií." />{/if}
    </section>
  </div>
</div>

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 20px !important; } .hlava { align-items: flex-start; }
  .dva { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 22px; } section { display: flex; flex-direction: column; min-height: 0; padding: 14px 8px 8px 16px; border-radius: 18px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--ciara); }
  .zahl { display: flex; align-items: center; justify-content: space-between; min-height: 38px; margin: 0 8px 8px 0; } h2 span { margin-left: 3px; font-weight: 550; color: var(--text-3); } .hladanie { display: flex; gap: 8px; margin: 0 8px 10px 0; } .hladanie .pole { flex: 1; }
  ul, ol { flex: 1; min-height: 0; margin: 0; padding: 0 8px 0 0; list-style: none; } .riadok { display: flex; align-items: center; gap: 13px; width: 100%; padding: 7px 10px; border-radius: 12px; } .riadok:hover { background: var(--plocha-2); }
  .logo { flex: none; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 10px; color: #fff; font: 850 14px var(--pismo-titul); } .t { flex: 1; } b, small { display: block; } b { font-weight: 680; } small { font-size: 13px; color: var(--text-2); }
  .znak { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: var(--plocha-2); } .riadok:hover .znak { background: var(--akcent); color: var(--na-akcente); } .je .znak { background: var(--akcent-jemny); color: var(--akcent-text); } .cely { margin: 10px 8px 6px 0; } .nic { padding: 14px 10px; }
  ol li { display: flex; align-items: center; gap: 12px; padding: 0 6px 0 2px; border-radius: 12px; } ol li:hover { background: var(--plocha-2); } .tahana { position: relative; z-index: 2; background: var(--plocha) !important; box-shadow: var(--tien), inset 0 0 0 2px var(--akcent); }
  .chyt { display: grid; place-items: center; width: 32px; height: 44px; border-radius: 9px; color: var(--text-3); cursor: grab; touch-action: none; } .chyt:hover { color: var(--text); } .tahana .chyt { cursor: grabbing; } .cislo { width: 22px; text-align: right; font-weight: 650; color: var(--text-3); }
  @media (max-width: 760px) { .stranka { height: auto; } .dva { grid-template-columns: minmax(0, 1fr); } }
</style>
