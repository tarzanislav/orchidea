<script module lang="ts">
  /** Kde bol program naposledy (návrat zo Sťahovania alebo Nastavení). */
  let poloha: { den: number; prva: number; y: number } | null = null
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import { trvanie } from '../lib/slovnik'
  import BezIptv from './BezIptv.svelte'
  import Bok from './Bok.svelte'
  import Front from './Front.svelte'
  import Odporucane from './Odporucane.svelte'
  import type { Odporucana, Relacia, Stanica } from './most'
  import { app, cisty, hodiny, kedy, menoDna, obnov, obnovStanice, ukazOdporucane, urob, vKinovni } from './stav.svelte'

  const S_ARCHIVOM = '~archiv', OBLUBENE = '~oblubene', VSETKY = '~vsetky'
  const SIRKA = 206, LAVY = 36
  const pasy: [string, string][] = [['teraz', 'Práve beží'], ['dopoludnia', 'Dopoludnia'], ['popoludni', 'Popoludní'], ['vecer', 'Večer'], ['noc', 'V noci']]
  let sirka = $state(0)
  let hladat = $state('')
  let prva = $state(0)
  let detail = $state<{ s: Stanica; r: Relacia } | null>(null)
  let platno: HTMLElement | undefined = $state()

  /* Bez IPTV je program z verejných stránok staníc: bez archívu a obľúbených. */
  const bez = $derived(!app.stav?.ucet)
  const skupina = $derived(bez ? (app.kategorie.some((k) => k.id === app.skupina) ? app.skupina! : VSETKY) : app.skupina ?? (app.stanice.some((s) => s.oblubena) ? OBLUBENE : S_ARCHIVOM))
  /* Obľúbené majú vlastné poradie, rovnaké ako vo Večernici. */
  const oblubene = $derived(app.stanice.filter((s) => s.oblubena).sort((a, b) => a.poradie! - b.poradie!))
  const vybrane = $derived(hladat ? app.stanice.filter((s) => cisty(s.meno).includes(cisty(hladat))) : skupina === OBLUBENE ? oblubene : app.stanice.filter((s) => skupina === VSETKY || (skupina === S_ARCHIVOM ? s.archiv > 0 : s.kategoria === skupina)))
  /* Skupiny v ponuke vľavo; prázdna skupina od poskytovateľa sa neukáže. */
  const skupiny = $derived.by((): [string, string, number][] => {
    const pocty = new Map<string | null, number>()
    for (const s of app.stanice) pocty.set(s.kategoria, (pocty.get(s.kategoria) ?? 0) + 1)
    const vlastne: [string, string, number][] = bez ? [] : [[OBLUBENE, 'Môj program', oblubene.length], [S_ARCHIVOM, 'S archívom', app.stanice.filter((s) => s.archiv > 0).length]]
    return [...vlastne, [VSETKY, 'Všetky', app.stanice.length], ...app.kategorie.map((k): [string, string, number] => [k.id, k.meno, pocty.get(k.id) ?? 0]).filter(([, , n]) => n)]
  })
  const naraz = $derived(Math.max(1, Math.floor((sirka - LAVY) / SIRKA)))
  const od = $derived(Math.min(prva, Math.max(0, vybrane.length - naraz)))
  const stlpce = $derived(vybrane.slice(od, od + naraz))
  const relacie = $derived(new Map((app.program?.den === (app.program?.dnes ?? 0) + app.den ? (app.program?.stanice ?? []) : []).map((p) => [p.kluc, p])))
  const teraz = $derived(app.stav?.teraz ?? 0)
  const dni = $derived.by(() => { const z = Math.min(7 - 6, Math.max(-30, app.den - 4)); return Array.from({ length: 7 }, (_, i) => z + i) })

  /* Server sa pýta len na stanice, ktoré sú práve vidieť. */
  $effect(() => {
    const k = stlpce.map((s) => s.kluc)
    if (sirka && k.join() !== app.viditelne.join()) {
      app.viditelne = k
      void obnov()
    }
  })

  const pasRelacie = (r: Relacia): string => {
    if (r.od <= teraz && teraz < r.do) return 'teraz'
    const h = (Math.floor((r.od + (app.stav?.pasmo_min ?? 0) * 60) / 3600)) % 24
    return h < 5 || h >= 22 ? 'noc' : h < 12 ? 'dopoludnia' : h < 17 ? 'popoludni' : 'vecer'
  }
  /** Pásy v poradí času: pri dnešku je „Práve beží“ medzi tým, čo bolo, a tým, čo príde. */
  const riadky = $derived.by(() => {
    type Riadok = { id: string; nazov: string; bunky: Relacia[][] }
    const poradie = ['dopoludnia', 'popoludni', 'vecer', 'noc']
    const v = stlpce.map((s) => relacie.get(s.kluc)?.relacie ?? [])
    const kde = (r: Relacia) => { const p = pasRelacie(r); return p === 'teraz' ? p : `${p}${r.do <= teraz ? '' : '+'}` }
    const kluce = app.den === 0 ? [...poradie, 'teraz', ...poradie.map((p) => `${p}+`)] : poradie.map((p) => (app.den > 0 ? `${p}+` : p))
    return kluce.map((id): Riadok => ({ id, nazov: pasy.find((p) => id.startsWith(p[0]))![1], bunky: v.map((x) => x.filter((r) => kde(r) === id)) })).filter((r) => r.bunky.some((b) => b.length))
  })
  const nacitava = $derived(stlpce.some((s) => !relacie.get(s.kluc)?.relacie))

  /* Poloha: po zmene dňa na „práve beží“ alebo večer, pri listovaní staníc ostane tá istá časť dňa. */
  let ciel = $state<string | null>(poloha?.den === app.den ? null : app.den === 0 ? 'teraz' : 'vecer')
  onMount(() => {
    if (poloha?.den === app.den) { prva = poloha.prva; const y = poloha.y; void tick().then(() => platno?.scrollTo(0, y)) }
    return () => (poloha = { den: app.den, prva: od, y: posun })
  })
  let posun = 0
  const casti = () => [...(platno?.querySelectorAll<HTMLElement>('[data-pas]') ?? [])]
  function skoc(id: string, plynule = false) {
    const v = casti(), c = v.find((x) => x.dataset.pas === id) ?? v.find((x) => x.dataset.pas === `${id}+`) ?? (id === 'teraz' ? undefined : v.find((x) => x.dataset.pas === 'vecer' || x.dataset.pas === 'vecer+'))
    if (c) platno?.scrollTo({ top: c.offsetTop - 58, behavior: plynule ? 'smooth' : 'auto' })
  }
  $effect(() => { void riadky; if (ciel) { const c = ciel; void tick().then(() => skoc(c)) } })
  function den(d: number) { app.den = d; ciel = d === 0 ? 'teraz' : 'vecer'; detail = null; void obnov() }
  /** Odporúčaná relácia: jej deň v programe a podrobnosti. */
  function odporucana(o: Odporucana) {
    if (o.den !== app.den && o.den >= -30 && o.den <= 7) den(o.den)
    const s = app.stanice.find((s) => s.kluc === o.kluc)
    detail = { s: s ?? { kluc: '', meno: o.stanica ?? 'Stanica nie je v zozname', cislo: 0, archiv: 0, kategoria: null, logo: false, oblubena: false, poradie: null }, r: o.relacia }
  }
  function listuj(o: number) {
    if (!ciel) ciel = casti().filter((x) => x.offsetTop - 60 <= (platno?.scrollTop ?? 0)).pop()?.dataset.pas ?? null
    prva = Math.max(0, Math.min(vybrane.length - naraz, od + o))
  }
  function koliesko(e: WheelEvent) {
    if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) { e.preventDefault(); listuj((e.deltaX || e.deltaY) > 0 ? 1 : -1) } else ciel = null
  }
  function klaves(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement) return
    if (e.key === 'ArrowRight') listuj(1)
    else if (e.key === 'ArrowLeft') listuj(-1)
    else if (e.key === 'Escape') detail = null
    else if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End'].includes(e.key)) ciel = null
  }
  const klik = (s: Stanica, r: Relacia) => urob('relacia', { stanica: s.kluc, od: r.od, urob: 'klik' })
  const veta = (r: Relacia) => [r.druh, r.rok, trvanie(Math.max(1, Math.round((r.do - r.od) / 60)))].filter(Boolean).join(' · ')
  const vofronte = (r: Relacia) => r.stav === 'uloha' && !!r.popis?.includes('Na stiahnutie')
  const farba = (m: string) => { let h = 0; for (const c of m) h = (h * 31 + c.codePointAt(0)!) % 360; return `oklch(48% 0.12 ${h})` }
  async function hviezda(s: Stanica) { await urob('oblubena', { stanica: s.kluc }); if (skupina === OBLUBENE && !app.skupina) app.skupina = OBLUBENE; await obnovStanice() }
  const front = $derived((app.stahovanie?.navrh.length ?? 0) > 0)
  /* detail ukazuje živý stav relácie */
  const vyb = $derived(detail && { s: detail.s, r: relacie.get(detail.s.kluc)?.relacie?.find((r) => r.od === detail!.r.od) ?? detail.r })
</script>

<svelte:window onkeydown={klaves} />

{#snippet znacky(r: Relacia)}
  {#if r.stiahnute && r.stav !== 'uloha'}<em class="mam"><Ikona meno="stiahnut" v={15} />Stiahnuté</em>
  {:else if r.stiahnute_inde}<em><Ikona meno="stiahnut" v={15} />Stiahnuté na inom počítači</em>{/if}
  {#if r.rozpozerane}<em><Ikona meno="hrat" v={15} />Rozpozerané</em><span class="priebeh"><i style:width={`${r.rozpozerane * 100}%`}></i></span>
  {:else if r.pozrete}<em class="mam"><Ikona meno="fajka" v={15} />Videné</em>
  {:else if r.chcem}<em><Ikona meno="zalozkaplna" v={15} />Chcem vidieť</em>{/if}
{/snippet}

<div class="dve" class:front>
  <Bok>
    {#snippet pole()}<label class="pole"><Ikona meno="hladat" v={17} /><input id="hladat-stanicu" bind:value={hladat} oninput={() => (prva = 0)} placeholder="Hľadať stanicu" aria-label="Hľadať stanicu" />{#if hladat}<button onclick={() => (hladat = '')} aria-label="Zmazať hľadanie" title="Zmazať hľadanie"><Ikona meno="x" v={16} /></button>{/if}</label>{/snippet}
    <h2>Stanice</h2>
    {#each skupiny as [id, meno, pocet] (id)}<button class="kat" aria-pressed={!hladat && skupina === id} onclick={() => { app.skupina = id; hladat = ''; prva = 0 }} title={meno}><span class="jeden">{meno}</span><small class="cisla">{pocet}</small></button>{/each}
  </Bok>
  <div class="lava">
    <div class="rad1">
      <button class="tl ikona" onclick={() => den(app.den - 1)} disabled={app.den <= -30} aria-label="O deň skôr" title="O deň skôr"><Ikona meno="vlavo" v={18} /></button>
      <div class="dni">{#each dni as d (d)}<button class="pilulka" aria-pressed={d === app.den} onclick={() => den(d)}>{menoDna(d)}</button>{/each}</div>
      <button class="tl ikona" onclick={() => den(app.den + 1)} disabled={app.den >= 7} aria-label="O deň neskôr" title="O deň neskôr"><Ikona meno="vpravo" v={18} /></button>
      {#if !dni.includes(0)}<button class="tl" onclick={() => den(0)}>Dnes</button>{/if}
    </div>
    <div class="rad1">
      <div class="casti">{#each app.den === 0 ? pasy : pasy.slice(1) as [id, n] (id)}<button class="pilulka cast" onclick={() => { ciel = null; skoc(id, true) }}>{n}</button>{/each}</div>
      <span class="volno"></span>
      {#if app.odporucania.length && !app.odporucane}<button class="pilulka cast" onclick={() => ukazOdporucane(true)}>Odporúčané</button>{/if}
      <div class="listovanie"><button class="tl ikona" disabled={od === 0} onclick={() => listuj(-naraz)} aria-label="Predošlé stanice" title="Predošlé stanice"><Ikona meno="vlavo" v={18} /></button>
        <span class="cisla">{vybrane.length ? `${od + 1} – ${od + stlpce.length} z ${vybrane.length}` : '0'}</span>
        <button class="tl ikona" disabled={od + naraz >= vybrane.length} onclick={() => listuj(naraz)} aria-label="Ďalšie stanice" title="Ďalšie stanice (Shift a koliesko)"><Ikona meno="vpravo" v={18} /></button></div>
    </div>

    {#if app.odporucane}<Odporucane otvor={odporucana} skry={() => ukazOdporucane(false)} />{/if}

    <!-- svelte-ignore a11y_no_noninteractive_tabindex – oblasť sa posúva aj šípkami -->
    <div class="ram" bind:clientWidth={sirka}>
      {#if !app.stanice.length}<div class="prazdno">{#if bez && app.stav?.stranky_nejdu}<Kresba meno="bez-internetu" /><p>Program staníc sa nepodarilo načítať.<br />Skontroluj internet, o chvíľu to skúsim znova.</p>{:else if app.stav?.stanice && !bez}<p>V účte nie sú žiadne stanice.</p>{:else}<Kresba meno="nacitavam-program" /><p class="bezi">{bez ? 'Načítavam program staníc …' : 'Načítavam stanice …'}</p>{/if}</div>
      {:else if !vybrane.length}<div class="prazdno"><p>{hladat ? 'Takú stanicu tu nemáš.' : skupina === OBLUBENE ? 'Môj program je zatiaľ prázdny. Stanicu doň pridáš hviezdičkou pri jej mene.' : 'V tejto skupine nie je žiadna stanica.'}</p>{#if bez}<button class="tl" onclick={() => (hladat = '')}>Zobraziť všetko</button>{:else}<button class="tl" onclick={() => { hladat = ''; app.skupina = S_ARCHIVOM }}>Stanice s archívom</button>{/if}</div>
      {:else}
        <div class="stlpce posuv" bind:this={platno} onwheel={koliesko} onscroll={() => (posun = platno?.scrollTop ?? 0)} style:--n={stlpce.length} role="region" aria-label="Program po staniciach" tabindex="0">
          <div class="roh"></div>
          {#each stlpce as s (s.kluc)}
            <div class="st">{#if app.loga[s.kluc]}<img src={app.loga[s.kluc]} alt="" />{:else}<span class="logo" style:background={farba(s.meno)}>{s.meno.replace(/[^\p{L}\p{N} ]/gu, '').split(' ').filter(Boolean).map((x) => x[0]).join('').slice(0, 2).toUpperCase()}</span>{/if}
              <div><b class="jeden" title={s.meno}>{s.meno}</b>{#if !bez}<small>{s.archiv ? `archív ${s.archiv} ${s.archiv === 1 ? 'deň' : s.archiv < 5 ? 'dni' : 'dní'}` : 'bez archívu'}</small>{/if}</div>
              {#if !bez}<button aria-pressed={s.oblubena} onclick={() => hviezda(s)} title={s.oblubena ? 'Odobrať z Môjho programu' : 'Pridať do Môjho programu'} aria-label={`${s.meno} v Mojom programe`}><Ikona meno={s.oblubena ? 'plna' : 'hviezda'} v={18} /></button>{/if}</div>
          {/each}
          {#each riadky as p (p.id)}
            <div class="pas" class:teraz={p.id === 'teraz'} data-pas={p.id}><span>{p.nazov}</span></div>
            {#each stlpce as s, i (s.kluc)}
              <div class="bunka" class:teraz={p.id === 'teraz'}>
                {#each p.bunky[i] ?? [] as r (r.od)}
                  <div class="obal">
                    <button class="rel {r.stav}" class:front={vofronte(r)} class:videne={r.pozrete && app.stav?.stlmit_pozrete} aria-disabled={r.stav === 'nedostupna'} title={r.stav === 'nedostupna' ? r.popis : undefined}
                      onclick={() => (r.stav === 'nedostupna' || bez ? (detail = { s, r }) : klik(s, r))} oncontextmenu={() => (detail = { s, r })}>
                      <time class="cisla">{hodiny(r.od)}</time>
                      <span class="telo"><b>{r.nazov}</b>
                        {#if p.id === 'teraz'}<span class="priebeh"><i style:width={`${((teraz - r.od) / (r.do - r.od)) * 100}%`}></i></span>{/if}
                        <small>{veta(r)}</small>
                        {#if r.podnazov}<small class="jeden">{r.podnazov}</small>{:else if r.opis && p.id !== 'noc'}<span class="opis">{r.opis}</span>{/if}
                        {#if r.kinovna}<em class="mam"><Ikona meno="film" v={15} />{vKinovni(r.kinovna)}</em>{/if}
                        {@render znacky(r)}
                        {#if r.stav === 'uloha'}<em><Ikona meno={vofronte(r) ? 'fajka' : 'stiahnut'} v={15} />{vofronte(r) ? 'Na stiahnutie' : r.popis}</em>{#if r.podiel}<span class="priebeh"><i style:width={`${r.podiel * 100}%`}></i></span>{/if}
                        {:else if r.stav === 'oznacena'}<em><Ikona meno="zvonec" v={15} />Pridá sa po odvysielaní</em>{/if}
                      </span>
                    </button>
                    <button class="info" onclick={() => (detail = { s, r })} aria-label={`Podrobnosti: ${r.nazov}`} title="Podrobnosti"><Ikona meno="viac" v={18} /></button>
                  </div>
                {/each}
              </div>
            {/each}
          {/each}
        </div>
        {#if nacitava && !riadky.length}<div class="prazdno nad"><p class="bezi">Načítavam program …</p></div>
        {:else if !riadky.length}<div class="prazdno nad"><p>Program na tento deň stanice nemajú.</p></div>{/if}
      {/if}
    </div>

    {#if vyb}
      {@const { s, r } = vyb}
      <div class="karta" role="dialog" aria-label={r.nazov}>
        <div class="info2"><h2>{r.nazov}</h2><p class="cisla">{s.meno} · {kedy(r.od)} – {hodiny(r.do)} · {veta(r)}</p>{#if r.podnazov}<p>{r.podnazov}</p>{/if}{#if r.kinovna}<p class="mam"><Ikona meno="film" v={16} />{vKinovni(r.kinovna)}</p>{/if}<div class="znacky">{@render znacky(r)}</div><p class="popis posuv">{r.opis ?? 'Stanica k relácii neposlala opis.'}</p>{#if r.stav === 'nedostupna'}<p class="nie">{r.popis}.</p>{/if}</div>
        <div class="tl-rad">
          {#if r.stav === 'stiahnut' || vofronte(r)}<button class="tl hlavne" onclick={() => klik(s, r)}><Ikona meno={vofronte(r) ? 'x' : 'stiahnut'} v={18} />{vofronte(r) ? 'Odobrať' : 'Pridať na stiahnutie'}</button>
          {:else if r.stav === 'buduca' || r.stav === 'oznacena'}<button class="tl hlavne" onclick={() => klik(s, r)}><Ikona meno="zvonec" v={18} />{r.stav === 'oznacena' ? 'Zrušiť označenie' : 'Pridať po odvysielaní'}</button>{/if}
          <button class="tl ikona" onclick={() => (detail = null)} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button>
        </div>
      </div>
    {/if}
  </div>
  <aside>{#if bez && !front}<BezIptv />{:else}<Front />{/if}</aside>
</div>

<style>
  .dve { display: grid; grid-template-columns: var(--bok) minmax(0, 1fr) 340px; height: 100%; }
  aside { display: grid; min-height: 0; background: var(--panel); box-shadow: inset 1px 0 0 var(--ciara); }
  .lava { position: relative; display: flex; flex-direction: column; gap: 10px; min-height: 0; padding: 14px 14px 14px 18px; }
  .rad1 { display: flex; align-items: center; gap: 8px; } .volno { flex: 1; } .dni, .casti { display: flex; gap: 5px; min-width: 0; overflow: hidden; } .pilulka { flex: none; }
  .cast { background: none; box-shadow: inset 0 0 0 1.5px var(--ciara); } .rad1 .ikona { flex: none; } .tl:disabled { opacity: 0.4; cursor: default; }
  .listovanie { flex: none; display: flex; align-items: center; gap: 6px; } .listovanie span { min-width: 92px; text-align: center; font-weight: 600; font-size: 14px; color: var(--text-2); }
  .ram { position: relative; flex: 1; min-height: 0; }
  .stlpce { position: absolute; inset: 0; display: grid; grid-template-columns: 36px repeat(var(--n), minmax(0, 1fr)); grid-template-rows: 56px; grid-auto-rows: max-content; align-content: start; border-radius: 14px; background: var(--panel); box-shadow: 0 0 0 1px var(--ciara); overflow-x: hidden; overflow-y: scroll; }
  .stlpce:focus-visible { outline: none; }
  .roh { position: sticky; top: 0; left: 0; z-index: 4; background: var(--panel); box-shadow: inset 0 -1px 0 var(--ciara-2); }
  .st { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 10px; height: 56px; padding: 0 6px 0 10px; background: var(--panel); box-shadow: inset 0 -1px 0 var(--ciara-2); }
  .st div { flex: 1; } .st b { display: block; font: 750 15px/1.25 var(--pismo-titul); } .st small { font-size: 12.5px; color: var(--text-3); margin: 0; }
  .st img { width: 38px; height: 34px; object-fit: contain; border-radius: 6px; } .st button { padding: 6px; color: var(--text-3); } .st button[aria-pressed='true'], .st button:hover { color: var(--zlata); }
  .logo { flex: none; display: grid; place-items: center; width: 34px; height: 34px; border-radius: 9px; color: #fff; font: 850 13px var(--pismo-titul); }
  .pas { position: sticky; left: 0; z-index: 2; display: flex; justify-content: center; background: var(--plocha-2); border-top: 1px solid var(--ciara-2); }
  .pas span { position: sticky; top: 64px; height: fit-content; padding: 12px 0; writing-mode: vertical-rl; transform: rotate(180deg); font-weight: 700; font-size: 13px; color: var(--text-2); white-space: nowrap; }
  .pas.teraz { background: var(--akcent); } .pas.teraz span { color: var(--na-akcente); }
  .bunka { display: flex; flex-direction: column; gap: 5px; padding: 7px 6px 11px; min-height: 104px; border-top: 1px solid var(--ciara-2); border-left: 1px solid var(--ciara); } .bunka.teraz { background: color-mix(in oklab, var(--panel), var(--akcent) 7%); }
  .obal { position: relative; } .info { position: absolute; top: 5px; right: 4px; padding: 3px; border-radius: 7px; background: var(--plocha-2); color: var(--text-2); opacity: 0; } .obal:hover .info, .info:focus-visible { opacity: 1; }
  .rel { display: grid; grid-template-columns: 42px minmax(0, 1fr); gap: 6px; width: 100%; padding: 8px 9px 9px; border-radius: 10px; transition: background-color 0.12s; }
  .rel.stiahnut, .rel.uloha, .rel.program { background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); }
  .rel:not(.nedostupna):hover { background: color-mix(in oklab, var(--plocha), var(--akcent) 14%); }
  .rel.front, .rel.oznacena { background: var(--akcent-jemny); box-shadow: inset 0 0 0 2px var(--akcent); }
  .videne { opacity: 0.55; } .videne:hover, .videne:focus-visible { opacity: 1; } .znacky { display: flex; flex-wrap: wrap; gap: 0 16px; } .znacky:empty { display: none; } .znacky .priebeh { width: 90px; align-self: center; }
  .nedostupna, .buduca { color: var(--text-2); } .nedostupna { cursor: default; }
  time { font-weight: 700; font-size: 14px; line-height: 1.4; color: var(--text-2); } .rel b { display: block; font-weight: 700; font-size: 15px; line-height: 1.3; overflow-wrap: anywhere; } .nedostupna b { font-weight: 600; }
  .rel small { display: block; margin-top: 1px; font-size: 13px; color: var(--text-2); }
  .opis { display: -webkit-box; margin-top: 2px; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-size: 13px; line-height: 1.38; color: var(--text-2); }
  .priebeh { display: block; height: 4px; margin: 5px 0 3px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); } .priebeh i { display: block; height: 100%; background: var(--akcent); }
  em { display: flex; align-items: center; gap: 5px; margin-top: 4px; font-style: normal; font-weight: 700; font-size: 13px; color: var(--akcent-text); }
  em.mam, .info2 .mam { color: var(--dobre); } .info2 .mam { display: flex; align-items: center; gap: 6px; font-weight: 700; }
  .prazdno { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 14px; text-align: center; font-size: 17px; color: var(--text-2); } .nad { pointer-events: none; }
  .bezi { animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } }
  .karta { position: absolute; inset: auto 22px 24px 26px; z-index: 6; display: flex; align-items: flex-start; gap: 20px; padding: 18px 20px; border-radius: 16px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara-2), var(--tien); animation: hore 0.2s var(--plynule); } @keyframes hore { from { transform: translateY(12px); opacity: 0; } }
  .info2 { flex: 1; user-select: text; } .info2 p { margin-top: 4px; color: var(--text-2); } .popis { max-height: 132px; } .nie { color: var(--zle) !important; font-weight: 650; } .tl-rad { display: flex; gap: 8px; }
  @media (max-width: 1240px) { .dve { --bok: 196px; grid-template-columns: var(--bok) minmax(0, 1fr) 290px; } }
  @media (max-width: 960px) { .dve { grid-template-columns: var(--bok) minmax(0, 1fr); } aside { display: none; } }
</style>
