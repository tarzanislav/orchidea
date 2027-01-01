<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import Casti from '../komponenty/nastavenia/Casti.svelte'
  import { ponuka } from '../lib/ukony.svelte'
  import Vzhlad from '../komponenty/nastavenia/Vzhlad.svelte'
  import { onMount } from 'svelte'
  import InePocitace from './InePocitace.svelte'
  import { prikaz, type Kinovna, type LyPriecinok, type Nastavenia } from './most'
  import { kn } from './kn.svelte'
  import { albumov, ly, skladieb } from './ly.svelte'
  import { app, chod, obnov, oznam, testovaciRezim, urob, vzhlad } from './stav.svelte'
  const JAZYKY: Record<string, string> = { slk: 'Slovenčina', ces: 'Čeština', eng: 'Angličtina', deu: 'Nemčina', hun: 'Maďarčina', pol: 'Poľština', fra: 'Francúzština', spa: 'Španielčina', ita: 'Taliančina', sk: 'Slovenčina', cs: 'Čeština', en: 'Angličtina', de: 'Nemčina', hu: 'Maďarčina', pl: 'Poľština' }
  let n = $state<Nastavenia | null>(null)
  let prepina = $state(false)
  const test = $derived(!!app.stav?.testovaci)
  let tmdb = $state(''), histra = $state(''), odpaja = $state(false)
  const jazyky = $derived(n ? n.jazyky.split(/[ ,]+/).filter(Boolean) : [])
  async function nacitaj() { n = await prikaz<Nastavenia>('nastavenia') }
  /* Okno zberača meraní sa ponúka len na počítači, kde je zberač nastavený. */
  let zberac = $state(false)
  onMount(() => { void nacitaj(); prikaz<boolean>('zberac').then((je) => (zberac = je), () => {}) })
  /* Priečinky s hudbou a zvuk; kým je stránka otvorená, čítanie vidno priebežne. */
  async function nacitajHudbu() { if (test) return; await ly.nacitaj(); if (!ly.zvuk) await ly.nacitajZvuk() }
  $effect(() => { void app.stahovanie; void nacitajHudbu().catch(() => {}) })
  function odoberPriecinok(p: LyPriecinok) { ponuka.otazka = { nadpis: `Odobrať priečinok ${p.nazov}?`, text: 'Súbory v počítači ostanú. Obľúbené a zoznamy si program pamätá 90 dní, vrátia sa, keď priečinok znova pridáš.', ano: 'Odobrať', urob: () => void urob('ly_priecinok', { urob: 'odober', id: p.id }) } }
  /* Priečinok z dialógu Windows a overenie kľúča prídu ako udalosť. */
  $effect(() => { void app.stahovanie?.priecinok; void app.stav; void nacitaj() })
  async function nastav(kluc: string, hodnota: string | number | boolean) {
    try { n = await prikaz<Nastavenia>('nastav', { kluc, hodnota: String(hodnota) }) } catch (e) { oznam((e as Error).message); await nacitaj() }
  }
  async function kluc(meno: 'tmdb' | 'histra', h: string) { await nastav(meno, h); if (meno === 'tmdb') tmdb = ''; else histra = ''; await obnov() }
  async function zrusVynechanu(i: number) { try { n = await prikaz<Nastavenia>('vynechana_zrus', { i }) } catch (e) { oznam((e as Error).message); await nacitaj() } }
  const odober = (i: number) => nastav('jazyky', jazyky.filter((_, x) => x !== i).join(','))
  const pridat = $derived(Object.entries(JAZYKY).filter(([k, m]) => k.length === 3 && !jazyky.some((j) => (JAZYKY[j] ?? j) === m)))
  /** Vymení jazyk `i` s tým nad ním. */
  const presun = (i: number) => { const v = [...jazyky]; [v[i - 1], v[i]] = [v[i]!, v[i - 1]!]; void nastav('jazyky', v.join(',')) }
  /* Kým sa posuvník ťahá, mení sa len vzorka; uloží sa, keď ho človek pustí. */
  let velkost = $state<number | null>(null)
  const titulky = $derived(velkost ?? n?.titulky_velkost ?? 100)
  async function ulozVelkost() { if (velkost === null) return; await nastav('titulky_velkost', velkost); velkost = null; await obnov() }
  const casti = $derived(([['vzhlad', 'Vzhľad', 'paleta'], ...(test ? [] : [['prehravanie', 'Prehrávanie', 'hrat'], ['hudba', 'Hudba', 'hudba'], ['stahovanie', 'Sťahovanie', 'stiahnut'], ['ucty', 'Účty', 'osoba']]), ['program', 'TV program', 'program'], ...(n?.vymena ? [['pocitace', 'Iné počítače', 'opakovat']] : []), ...(zberac && !test ? [['zberac', 'Zberač meraní', 'okno']] : []), ['skusanie', 'Testovací režim', 'oko']] as [string, string, MenoIkony][]).map(([id, text, ikona]) => ({ id, text, ikona })))
</script>

{#snippet minuty(id: 'predstih_min' | 'presah_min', nazov: string, opis: string)}
  <div class="riadok"><span><b id={id}>{nazov}</b><small>{opis}</small></span><div class="krok" role="group" aria-labelledby={id}><button onclick={() => nastav(id, Math.max(0, n![id] - 1))} aria-label="Menej">−</button><output class="cisla">{n![id]}&nbsp;min</output><button onclick={() => nastav(id, n![id] + 1)} aria-label="Viac">+</button></div></div>
{/snippet}
{#snippet prepinac(id: 'dalsi_sam' | 'zvukovy_opis' | 'kapitoly' | 'odporucania' | 'stlmit_pozrete' | 'kinovna_filmy' | 'kinovna_serialy', nazov: string, opis: string)}
  <label class="riadok"><span><b>{nazov}</b>{#if opis}<small class="cisla">{opis}</small>{/if}</span><input type="checkbox" role="switch" id={`n-${id}`} checked={n![id]} onchange={(e) => nastav(id, e.currentTarget.checked)} /></label>
{/snippet}
{#snippet stopy(id: 'len_moje_zvuk' | 'len_moje_titulky', nazov: string, vsetky: string, moje: string)}
  <div class="riadok"><span><b>{nazov}</b><small>{n![id] ? moje : vsetky}</small></span><div class="segment" role="group" aria-label={nazov}>{#each [[false, 'Všetky jazyky'], [true, 'Len moje jazyky']] as const as [h, t] (t)}<button aria-pressed={n![id] === h} onclick={() => nastav(id, h)}>{t}</button>{/each}</div></div>
{/snippet}
{#snippet kinovna(k: Kinovna)}
  <div class="riadok"><span><b><i class="svetlo" class:ok={k.sparovana}></i>Kinovna</b>
      {#if k.sparovana}<small class="ma"><Ikona meno="fajka" v={15} />Pripojená, {k.server}</small><small class="cisla">{k.nacitava ? 'Načítavam zoznam titulov, zatiaľ ' : ''}{k.filmov.toLocaleString('sk')} filmov · {k.serialov.toLocaleString('sk')} seriálov</small>
      {:else}<small>Filmy a seriály z tvojho servera. V TV programe uvidíš, ktoré už máš.</small>{/if}
      {#if k.sprava}<small class="chyba" role="alert">{k.sprava}</small>{/if}</span>
    <div class="kluc">{#if !k.sparovana}<button class="tl hlavne" onclick={() => chod('prehlad')}>{k.kod ? 'Ukázať kód' : 'Pripojiť'}</button>
      {:else if odpaja}<button class="tl hlavne" onclick={() => { odpaja = false; void kn.odpoj() }}>Áno, odpojiť</button><button class="tl" onclick={() => (odpaja = false)}>Nechať</button>
      {:else}<button class="tl" onclick={() => (odpaja = true)}>Odpojiť</button>{/if}</div></div>
  <div class="riadok"><span><small class="ostava"><strong>Čo ostáva v tomto počítači:</strong> zoznam titulov, otvorené podrobnosti a plagáty, aby sa program servera nepýtal dookola. Názvy v týchto súboroch nie sú zašifrované, prečíta ich každý, kto sa dostane k tvojmu účtu vo Windows. Prihlásenie a adresa servera zašifrované sú. Odpojiť Kinovnu všetko zmaže.</small></span></div>
{/snippet}
{#snippet sluzba(meno: 'tmdb' | 'histra', nazov: string, opis: string, ma: boolean, stav: string, hodnota: string, zmen: (h: string) => void)}
  <form class="riadok" onsubmit={(e) => { e.preventDefault(); void kluc(meno, hodnota) }}><span><b><i class="svetlo" class:ok={ma}></i>{nazov}</b><small>{opis}</small>{#if ma}<small class="ma"><Ikona meno="fajka" v={15} />Kľúč je uložený{stav ? `, ${stav}` : ''}</small>{/if}</span>
    <div class="kluc"><input id={meno} type="password" value={hodnota} oninput={(e) => zmen(e.currentTarget.value)} placeholder={ma ? 'Nový API kľúč' : 'API kľúč'} aria-label={`${nazov} – API kľúč`} autocomplete="off" /><button class="tl hlavne" disabled={!hodnota.trim()}>Uložiť</button>{#if ma}<button type="button" class="tl" onclick={() => kluc(meno, '')}>Zmazať</button>{/if}</div></form>
{/snippet}

{#if n}
<Casti {casti}>
  <section id="vzhlad"><h2>Vzhľad</h2><Vzhlad rezim={app.rezim} tema={app.tema} zmenRezim={(rezim) => vzhlad({ rezim })} zmenTemu={(tema) => vzhlad({ tema })} /></section>
  {#if !test}
  <section id="prehravanie"><h2>Prehrávanie</h2>
    <div class="riadok hore"><span><b>Jazyk zvuku</b><small>Prvý, ktorý film alebo relácia má, sa prehrá sám a v stiahnutom súbore bude predvolený. Poradie zmeníš šípkami.</small></span><ol>{#each jazyky as j, i (j)}{@const m = JAZYKY[j] ?? j}<li><span class="cisla">{i + 1}</span>{m}<button class="vyssie" onclick={() => presun(i)} disabled={!i} aria-label={`${m} vyššie`} title="Vyššie"><Ikona meno="dole" v={16} /></button><button onclick={() => presun(i + 1)} disabled={i === jazyky.length - 1} aria-label={`${m} nižšie`} title="Nižšie"><Ikona meno="dole" v={16} /></button><button onclick={() => odober(i)} disabled={jazyky.length < 2} aria-label={`Odobrať ${m}`} title="Odobrať"><Ikona meno="x" v={16} /></button></li>{/each}
      {#if pridat.length && jazyky.length < 8}<li class="pridat"><Ikona meno="plus" v={16} /><select aria-label="Pridať jazyk" onchange={(e) => { void nastav('jazyky', [...jazyky, e.currentTarget.value].join(',')); e.currentTarget.value = '' }}><option value="">Pridať jazyk</option>{#each pridat as [k, m] (k)}<option value={k}>{m}</option>{/each}</select></li>{/if}</ol></div>
    <div class="riadok"><span><b>Titulky</b><small>{{ auto: 'K cudziemu zvuku podľa poradia jazykov', vzdy: 'Zapnú sa pri každom filme, ktorý ich má', nikdy: 'Zapneš si ich pri prehrávaní' }[n.titulky_kedy]}</small></span><div class="segment" role="group" aria-label="Titulky">{#each [['auto', 'Keď treba'], ['vzdy', 'Vždy'], ['nikdy', 'Nikdy']] as [h, m] (h)}<button aria-pressed={n.titulky_kedy === h} onclick={() => nastav('titulky_kedy', h!)}>{m}</button>{/each}</div></div>
    <div class="riadok"><span><b>Veľkosť titulkov</b><small class="vzorka" style:font-size={`${(titulky / 100) * 16}px`}>Takto budú vyzerať.</small></span><div class="pos"><input id="velkost-titulkov" type="range" class="vzdy" min="70" max="160" step="5" value={titulky} oninput={(e) => (velkost = +e.currentTarget.value)} onchange={ulozVelkost} style:--p={`${((titulky - 70) / 90) * 100}%`} aria-label="Veľkosť titulkov" /><output class="cisla">{titulky} %</output></div></div>
    {@render prepinac('dalsi_sam', 'Ďalší diel pustiť sám', 'Po titulkoch na konci, s možnosťou zrušiť')}
  </section>
  <section id="hudba"><h2>Hudba</h2>
    {#each ly.kniznica?.priecinky ?? [] as p (p.id)}<div class="riadok" title={p.cesta}><span><b>{p.nazov}</b><small class:chyba={p.stav === 'chyba'}>{p.stav === 'chyba' ? 'Priečinok teraz nie je pripojený, skladby sa vrátia, keď bude' : p.stav === 'cita' ? `Číta sa …${p.skladieb ? ` zatiaľ ${skladieb(p.skladieb)}` : ''}` : `${albumov(p.albumov)}, ${skladieb(p.skladieb)}`}</small></span><button class="tl tiche" onclick={() => odoberPriecinok(p)}>Odobrať</button></div>{/each}
    <div class="riadok"><span><b>Priečinky s hudbou</b><small>Súbory ostávajú na mieste. Čo do priečinka pribudne, ukáže sa samo.</small>{#if ly.kniznica?.preskocenych}<small class="cisla">Súbory, ktoré sa nedali prečítať: {ly.kniznica.preskocenych.toLocaleString('sk')}</small>{/if}</span><button class="tl" onclick={() => urob('ly_priecinok', { urob: 'vyber' })}><Ikona meno="plus" v={18} />Pridať priečinok</button></div>
    {#if ly.zvuk}
    <label class="riadok"><span><b>Vyrovnať hlasitosť</b><small>Skladby aj rádiá znejú rovnako nahlas</small></span><input type="checkbox" role="switch" id="n-hudba-vyrovnat" checked={ly.zvuk.vyrovnat} onchange={(e) => ly.nacitajZvuk({ vyrovnat: e.currentTarget.checked })} /></label>
    <label class="riadok"><span><b>Ladenie 432 Hz</b><small>Všetko znie o kúsok nižšie, tempo ostane rovnaké</small></span><input type="checkbox" role="switch" id="n-hudba-ladenie" checked={ly.zvuk.ladenie} onchange={(e) => ly.nacitajZvuk({ ladenie: e.currentTarget.checked })} /></label>
    {/if}
  </section>
  <section id="stahovanie"><h2>Sťahovanie</h2>
    <div class="riadok"><span><b>Priečinok</b><small class="cesta">{n.priecinok}</small></span><button class="tl" onclick={() => urob('vyber_priecinok')}><Ikona meno="priecinok" v={18} />Zmeniť</button></div>
    <div class="riadok"><span><b>Tempo</b><small>{n.tempo ? `Šetrí server: archív sa sťahuje najviac ${n.tempo}× rýchlejšie, než sa pozerá` : 'Archív sa sťahuje tak rýchlo, ako server dovolí'}</small></span><div class="segment">{#each [[2, 'Šetrné'], [4, 'Stredné'], [0, 'Naplno']] as [h, t] (h)}<button aria-pressed={n.tempo === h} onclick={() => nastav('tempo', h!)}>{t}</button>{/each}</div></div>
    <div class="riadok"><span><b>Názvy súborov</b><small>{n.nazvoslovie === 1 ? 'Názov filmu (2021).mkv' : 'Nazov.filmu.2021.1080p.mkv'}</small></span><div class="segment">{#each [[2, 'S bodkami'], [1, 'S medzerami']] as [h, t] (h)}<button aria-pressed={n.nazvoslovie === h} onclick={() => nastav('nazvoslovie', h!)}>{t}</button>{/each}</div></div>
    {@render prepinac('kapitoly', 'Doplniť kapitoly', 'Pravidelné značky na rýchle preskakovanie')}
    {@render stopy('len_moje_zvuk', 'Zvuk', 'Na stiahnutie budú označené všetky jazyky zvuku', 'Označené budú len jazyky z poradia v časti Prehrávanie. Keď ich relácia nemá, označí sa všetko.')}
    {@render stopy('len_moje_titulky', 'Titulky v súbore', 'Na stiahnutie budú označené všetky titulky', 'Označené budú len titulky v jazykoch z poradia v časti Prehrávanie')}
    {@render prepinac('zvukovy_opis', 'Zvukový opis', 'Zvuk s komentárom obrazu pre nevidiacich')}
    {#if n.vynechane.length}<div class="riadok hore"><span><b>Stále vynechávané</b><small>Tieto stopy sa na stanici samy neoznačia</small></span><ol>{#each n.vynechane as v, i (`${v.stanica} ${v.stopa} ${i}`)}<li><b class="jeden">{v.stanica}: {v.stopa}</b><button onclick={() => zrusVynechanu(i)} aria-label={`Znova označovať ${v.stopa} na stanici ${v.stanica}`} title="Znova označovať"><Ikona meno="x" v={16} /></button></li>{/each}</ol></div>{/if}
    <div class="riadok"><span><b>Staršie stiahnuté súbory</b><small>Súborom stiahnutým do 28. 12. 2026 chýba údaj, pre ktorý VLC pri prepnutí zvuku na pár sekúnd stíchne</small></span><button class="tl" onclick={() => urob('oprav_subory')}>Opraviť</button></div>
  </section>
  <section id="ucty"><h2>Účty</h2>
    {@render kinovna(n.kinovna)}
    <div class="riadok"><span><b><i class="svetlo" class:ok={app.stav?.ucet}></i>IPTV</b><small>{app.stav?.ucet ? app.stav.server : 'TV program je zatiaľ z verejných stránok staníc'}</small></span>{#if app.stav?.ucet}<button class="tl" onclick={() => urob('zmen_ucet')}>Zmeniť účet</button>{:else}<button class="tl hlavne" onclick={() => (app.prihlasenie = true)}>Pridať IPTV</button>{/if}</div>
    {@render sluzba('histra', 'Histra', 'Čo si už videl. Nepovinné.', n.histra, n.histra_stav, histra, (h) => (histra = h))}
    {@render sluzba('tmdb', 'TMDB', 'Plagáty, opisy a pôvodné názvy filmov a seriálov. Program používa TMDB API, TMDB ho však neschvaľuje ani neoveruje.', n.tmdb, '', tmdb, (h) => (tmdb = h))}
  </section>
  {/if}
  <section id="program"><h2>TV program</h2>
    {#if !test}{@render minuty('predstih_min', 'Začať skôr', 'Pri sťahovaní relácie z archívu. Tieto minúty ostanú v súbore, relácia sa začne kapitolou')}
    {@render minuty('presah_min', 'Skončiť neskôr', 'Aby koniec nechýbal, keď relácia mešká')}{/if}
    {@render prepinac('odporucania', 'Odporúčania', 'Čo odporúča Večernica, nájdeš v TV programe pod Tipy')}
    {@render prepinac('stlmit_pozrete', 'Stlmiť videné', 'Filmy a seriály, ktoré si už videl, budú v programe menej výrazné')}
    {#if n.kinovna.sparovana}
    {@render prepinac('kinovna_filmy', 'Filmy, ktoré máš v Kinovni', `Značka pri relácii${n.kinovna.filmov ? `, v Kinovni ${n.kinovna.filmov.toLocaleString('sk')}` : ''}`)}
    {@render prepinac('kinovna_serialy', 'Seriály, ktoré máš v Kinovni', `Značka pri relácii${n.kinovna.serialov ? `, v Kinovni ${n.kinovna.serialov.toLocaleString('sk')}` : ''}. Keď vypneš oboje, server Kinovny sa nepýta na nič.`)}{/if}
  </section>
  {#if n.vymena}<InePocitace v={n.vymena} zmena={nacitaj} />{/if}
  {#if zberac && !test}
  <section id="zberac"><h2>Zberač meraní</h2>
    <div class="riadok"><span><b>Stav krabičiek a merania</b><small>Otvorí sa vo vlastnom okne</small></span><button class="tl" onclick={() => urob('zberac', { urob: 'otvor' })}><Ikona meno="okno" v={18} />Otvoriť okno zberača</button></div>
  </section>
  {/if}
  <section id="skusanie"><h2>Testovací režim</h2>
    <label class="riadok"><span><b>Vymyslené údaje namiesto tvojich</b><small>{test ? 'Zapnutý. Po vypnutí uvidíš svoje stanice a filmy presne tak, ako predtým.' : 'Na vyskúšanie programu. Tvoje IPTV, sťahovanie aj prenos medzi počítačmi sa odpoja, nič sa nezmaže. Rozrobené sťahovania sa pozastavia.'}</small></span><input type="checkbox" role="switch" checked={test} disabled={prepina} onchange={async (e) => { const ano = e.currentTarget.checked; prepina = true; await testovaciRezim(ano); prepina = false }} /></label>
    <p class="verzia">ORCHIDEA {app.stav?.verzia}</p>
  </section>
</Casti>
{/if}

<style>
  .cesta { user-select: text; overflow-wrap: anywhere; } .verzia { margin-top: 26px; font-size: 13.5px; color: var(--text-3); }
  .ostava { max-width: 78ch; line-height: 1.5; } .ostava strong { color: var(--text-2); }
  .riadok small.ma { display: flex; align-items: center; gap: 5px; color: var(--dobre); font-weight: 650; } .riadok small.chyba { color: var(--zle); font-weight: 650; }
  .pridat { color: var(--text-2); } .pridat select { flex: 1; height: 100%; border: 0; background: none; font-weight: 600; cursor: pointer; } .pridat option { background: var(--plocha); color: var(--text); }
  .kluc { display: flex; gap: 8px; } .kluc input { width: 210px; height: 38px; padding: 0 13px; border: 1.5px solid var(--ciara-2); border-radius: 10px; background: var(--plocha); } .tl:disabled { opacity: 0.45; }
  @media (max-width: 760px) { .kluc { flex-wrap: wrap; } }
</style>
