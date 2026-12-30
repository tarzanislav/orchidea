<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { onMount } from 'svelte'
  import InePocitace from './InePocitace.svelte'
  import { prikaz, type Kinovna, type Nastavenia } from './most'
  import { app, obnov, oznam, testovaciRezim, urob, vzhlad, type Rezim } from './stav.svelte'
  const vzhlady = [['phalaenopsis', 'Purpurová'], ['vanda', 'Fialová'], ['dendrobium', 'Modrá'], ['cymbidium', 'Zelená'], ['oncidium', 'Zlatá'], ['grafit', 'Sivá']] as const
  const rezimy: [Rezim, string][] = [['den', 'Denný'], ['noc', 'Nočný'], ['auto', 'Podľa Windows']]
  const JAZYKY: Record<string, string> = { slk: 'Slovenčina', ces: 'Čeština', eng: 'Angličtina', deu: 'Nemčina', hun: 'Maďarčina', pol: 'Poľština', fra: 'Francúzština', spa: 'Španielčina', ita: 'Taliančina', sk: 'Slovenčina', cs: 'Čeština', en: 'Angličtina', de: 'Nemčina', hu: 'Maďarčina', pl: 'Poľština' }
  let n = $state<Nastavenia | null>(null)
  let prepina = $state(false)
  const test = $derived(!!app.stav?.testovaci)
  let tmdb = $state(''), histra = $state(''), adresa = $state('')
  const jazyky = $derived(n ? n.jazyky.split(/[ ,]+/).filter(Boolean) : [])
  async function nacitaj() { n = await prikaz<Nastavenia>('nastavenia') }
  /* Okno zberača meraní sa ponúka len na počítači, kde je zberač nastavený. */
  let zberac = $state(false)
  onMount(() => { void nacitaj(); prikaz<boolean>('zberac').then((je) => (zberac = je), () => {}) })
  /* Priečinok z dialógu Windows a overenie kľúča prídu ako udalosť. */
  $effect(() => { void app.stahovanie?.priecinok; void app.stav; void nacitaj() })
  async function nastav(kluc: string, hodnota: string | number | boolean) {
    try { n = await prikaz<Nastavenia>('nastav', { kluc, hodnota: String(hodnota) }) } catch (e) { oznam((e as Error).message); await nacitaj() }
  }
  async function kluc(meno: 'tmdb' | 'histra', h: string) { await nastav(meno, h); if (meno === 'tmdb') tmdb = ''; else histra = ''; await obnov() }
  async function zrusVynechanu(i: number) { try { n = await prikaz<Nastavenia>('vynechana_zrus', { i }) } catch (e) { oznam((e as Error).message); await nacitaj() } }
  const odober = (i: number) => nastav('jazyky', jazyky.filter((_, x) => x !== i).join(','))
  const pridat = $derived(Object.entries(JAZYKY).filter(([k, m]) => k.length === 3 && !jazyky.some((j) => (JAZYKY[j] ?? j) === m)))
  const presun = (i: number) => { const v = [...jazyky]; [v[i - 1], v[i]] = [v[i]!, v[i - 1]!]; void nastav('jazyky', v.join(',')) }
</script>

{#snippet minuty(id: 'predstih_min' | 'presah_min', nazov: string, opis: string)}
  <div class="riadok"><span><b id={id}>{nazov}</b><small>{opis}</small></span><div class="krok" role="group" aria-labelledby={id}><button onclick={() => nastav(id, Math.max(0, n![id] - 1))} aria-label="Menej">−</button><output class="cisla">{n![id]}&nbsp;min</output><button onclick={() => nastav(id, n![id] + 1)} aria-label="Viac">+</button></div></div>
{/snippet}
{#snippet stopy(id: 'len_moje_zvuk' | 'len_moje_titulky', nazov: string, vsetky: string, moje: string)}
  <div class="riadok"><span><b>{nazov}</b><small>{n![id] ? moje : vsetky}</small></span><div class="segment" role="group" aria-label={nazov}>{#each [[false, 'Všetky jazyky'], [true, 'Len moje jazyky']] as const as [h, t] (t)}<button aria-pressed={n![id] === h} onclick={() => nastav(id, h)}>{t}</button>{/each}</div></div>
{/snippet}
{#snippet kinovna(k: Kinovna)}
  <form class="riadok" onsubmit={(e) => { e.preventDefault(); void urob('kinovna_sparuj', { adresa }) }}><span><b>Kinovna</b>
      {#if k.kod}<small>V Kinovni na webe alebo v telefóne potvrď nové zariadenie týmto kódom</small>
      {:else if k.sparovana}<small class="ma"><Ikona meno="fajka" v={15} />Spárovaná, {k.server}</small>{#if k.nacitava}<small class="cisla">Načítavam zoznam titulov, zatiaľ {(k.filmov + k.serialov).toLocaleString('sk')}</small>{/if}
      {:else}<small>V TV programe uvidíš, ktoré filmy a seriály už máš</small>{/if}
      {#if k.sprava}<small class="chyba" role="alert">{k.sprava}</small>{/if}</span>
    <div class="kluc">{#if k.kod}<output class="kod">{k.kod}</output><button type="button" class="tl" onclick={() => urob('kinovna_zrus')}>Zrušiť</button>
      {:else if k.sparovana}<button type="button" class="tl" onclick={() => urob('kinovna_odhlas')}>Odhlásiť</button>
      {:else}<input id="kinovna" bind:value={adresa} placeholder="Adresa servera" aria-label="Adresa servera Kinovny" autocomplete="off" spellcheck="false" /><button class="tl hlavne" disabled={!adresa.trim()}>Spárovať</button>{/if}</div></form>
{/snippet}
{#snippet sluzba(meno: 'tmdb' | 'histra', nazov: string, opis: string, ma: boolean, stav: string, hodnota: string, zmen: (h: string) => void)}
  <form class="riadok" onsubmit={(e) => { e.preventDefault(); void kluc(meno, hodnota) }}><span><b>{nazov}</b><small>{opis}</small>{#if ma}<small class="ma"><Ikona meno="fajka" v={15} />Kľúč je uložený{stav ? `, ${stav}` : ''}</small>{/if}</span>
    <div class="kluc"><input id={meno} type="password" value={hodnota} oninput={(e) => zmen(e.currentTarget.value)} placeholder={ma ? 'Nový API kľúč' : 'API kľúč'} aria-label={`${nazov} – API kľúč`} autocomplete="off" /><button class="tl hlavne" disabled={!hodnota.trim()}>Uložiť</button>{#if ma}<button type="button" class="tl" onclick={() => kluc(meno, '')}>Zmazať</button>{/if}</div></form>
{/snippet}

<div class="stranka posuv">
  <h1>Nastavenia</h1>
  {#if n}
    <section><h2>Vzhľad</h2>
      <div class="riadok"><span><b>Jas</b></span><div class="segment">{#each rezimy as [r, t] (r)}<button aria-pressed={app.rezim === r} onclick={() => vzhlad({ rezim: r })}>{t}</button>{/each}</div></div>
      <div class="riadok"><span><b>Farba</b></span><div class="farby">{#each vzhlady as [id, t] (id)}<button data-tema={id} data-rezim={document.documentElement.dataset.rezim} aria-pressed={app.tema === id} onclick={() => vzhlad({ tema: id })}><i></i>{t}</button>{/each}</div></div>
    </section>
    {#if !test}
    <section><h2>Sťahovanie</h2>
      <div class="riadok"><span><b>Priečinok</b><small class="cesta">{n.priecinok}</small></span><button class="tl" onclick={() => urob('vyber_priecinok')}><Ikona meno="priecinok" v={18} />Zmeniť</button></div>
      <div class="riadok"><span><b>Tempo</b><small>{n.tempo ? `Šetrí server: archív sa sťahuje najviac ${n.tempo}× rýchlejšie, než sa pozerá` : 'Archív sa sťahuje tak rýchlo, ako server dovolí'}</small></span><div class="segment">{#each [[2, 'Šetrné'], [4, 'Stredné'], [0, 'Naplno']] as [h, t] (h)}<button aria-pressed={n.tempo === h} onclick={() => nastav('tempo', h!)}>{t}</button>{/each}</div></div>
      {@render minuty('predstih_min', 'Začať skôr', 'Program nebýva presný. Tieto minúty ostanú v súbore, relácia sa začne kapitolou')}
      {@render minuty('presah_min', 'Skončiť neskôr', 'Aby nechýbal koniec, keď sa relácia predĺži')}
      <div class="riadok hore"><span><b>Poradie jazykov</b><small>Prvý jazyk, ktorý relácia má, bude v súbore predvolený.</small></span><ol>{#each jazyky as j, i (j)}<li><span class="cisla">{i + 1}.</span>{JAZYKY[j] ?? j}{#if i}<button onclick={() => presun(i)} aria-label={`${JAZYKY[j] ?? j} vyššie`} title="Vyššie" class="vyssie"><Ikona meno="dole" v={16} /></button>{/if}{#if jazyky.length > 1}<button onclick={() => odober(i)} aria-label={`Odobrať ${JAZYKY[j] ?? j}`} title="Odobrať"><Ikona meno="x" v={16} /></button>{/if}</li>{/each}
        {#if pridat.length && jazyky.length < 8}<li><select aria-label="Pridať jazyk" onchange={(e) => { void nastav('jazyky', [...jazyky, e.currentTarget.value].join(',')); e.currentTarget.value = '' }}><option value="">Pridať jazyk</option>{#each pridat as [k, m] (k)}<option value={k}>{m}</option>{/each}</select></li>{/if}</ol></div>
      {@render stopy('len_moje_zvuk', 'Zvuk', 'Na stiahnutie budú označené všetky jazyky zvuku', 'Označené budú len jazyky z poradia vyššie. Keď ich relácia nemá, označí sa všetko.')}
      {@render stopy('len_moje_titulky', 'Titulky', 'Na stiahnutie budú označené všetky titulky', 'Označené budú len titulky v jazykoch z poradia vyššie')}
      <label class="riadok"><span><b>Zvukový opis</b><small>Zvuk s komentárom obrazu pre nevidiacich</small></span><input type="checkbox" role="switch" checked={n.zvukovy_opis} onchange={(e) => nastav('zvukovy_opis', e.currentTarget.checked)} /></label>
      {#if n.vynechane.length}<div class="riadok hore"><span><b>Stále vynechávané</b><small>Tieto stopy sa na stanici samy neoznačia</small></span><ol>{#each n.vynechane as v, i (`${v.stanica} ${v.stopa} ${i}`)}<li>{v.stanica}: {v.stopa}<button onclick={() => zrusVynechanu(i)} aria-label={`Znova označovať ${v.stopa} na stanici ${v.stanica}`} title="Znova označovať"><Ikona meno="x" v={16} /></button></li>{/each}</ol></div>{/if}
      <p class="riadok pozn">Pred stiahnutím to pri každej relácii zmeníš klikom na jazyk v zozname Na stiahnutie.</p>
      <label class="riadok"><span><b>Kapitoly</b><small>Pravidelné značky na rýchle preskakovanie</small></span><input type="checkbox" role="switch" checked={n.kapitoly} onchange={(e) => nastav('kapitoly', e.currentTarget.checked)} /></label>
      <div class="riadok"><span><b>Názvy súborov</b><small>{n.nazvoslovie === 1 ? 'Názov filmu (2021).mkv' : 'Nazov.filmu.2021.1080p.mkv'}</small></span><div class="segment">{#each [[2, 'S bodkami'], [1, 'S medzerami']] as [h, t] (h)}<button aria-pressed={n.nazvoslovie === h} onclick={() => nastav('nazvoslovie', h!)}>{t}</button>{/each}</div></div>
      <div class="riadok"><span><b>Staršie stiahnuté súbory</b><small>Súborom stiahnutým do 28. 12. 2026 chýba údaj, pre ktorý VLC pri prepnutí zvuku na pár sekúnd stíchne</small></span><button class="tl" onclick={() => urob('oprav_subory')}>Opraviť</button></div>
    </section>
    <section><h2>Účty</h2>
      <div class="riadok"><span><b>IPTV</b><small>{app.stav?.ucet ? app.stav.server : 'TV program je zatiaľ z verejných stránok staníc'}</small></span>{#if app.stav?.ucet}<button class="tl" onclick={() => urob('zmen_ucet')}><Ikona meno="osoba" v={18} />Zmeniť účet</button>{:else}<button class="tl hlavne" onclick={() => (app.prihlasenie = true)}>Pridať IPTV</button>{/if}</div>
      {@render sluzba('tmdb', 'TMDB', 'Plagáty, opisy a pôvodné názvy filmov a seriálov. Program používa TMDB API, TMDB ho však neschvaľuje ani neoveruje.', n.tmdb, '', tmdb, (h) => (tmdb = h))}
      {@render sluzba('histra', 'Histra', 'Čo si už videl', n.histra, n.histra_stav, histra, (h) => (histra = h))}
      {@render kinovna(n.kinovna)}
    </section>
    {/if}
    <section><h2>TV program</h2>
      <label class="riadok"><span><b>Odporúčania</b><small>Čo odporúča Večernica, nájdeš v TV programe pod Tipy</small></span><input type="checkbox" role="switch" checked={n.odporucania} onchange={(e) => nastav('odporucania', e.currentTarget.checked)} /></label>
      <label class="riadok"><span><b>Stlmiť videné</b><small>Filmy a seriály, ktoré si už videl, budú v programe menej výrazné</small></span><input type="checkbox" role="switch" checked={n.stlmit_pozrete} onchange={(e) => nastav('stlmit_pozrete', e.currentTarget.checked)} /></label>
      {#if n.kinovna.sparovana}<p class="riadok pozn"><span>Ukázať pri reláciách, čo už máš v Kinovni. Zoznam titulov sa stiahne raz a potom sa raz denne doplní. Keď vypneš oboje, server Kinovny sa nepýta na nič.</span></p>
      <label class="riadok"><span><b>Filmy</b>{#if n.kinovna.filmov}<small class="cisla">v Kinovni {n.kinovna.filmov.toLocaleString('sk')}</small>{/if}</span><input type="checkbox" role="switch" checked={n.kinovna_filmy} onchange={(e) => nastav('kinovna_filmy', e.currentTarget.checked)} /></label>
      <label class="riadok"><span><b>Seriály</b>{#if n.kinovna.serialov}<small class="cisla">v Kinovni {n.kinovna.serialov.toLocaleString('sk')}</small>{/if}</span><input type="checkbox" role="switch" checked={n.kinovna_serialy} onchange={(e) => nastav('kinovna_serialy', e.currentTarget.checked)} /></label>{/if}
    </section>
    {#if n.vymena}<div class="ine"><InePocitace v={n.vymena} zmena={nacitaj} /></div>{/if}
    {#if zberac && !test}
    <section><h2>Zberač meraní</h2>
      <div class="riadok"><span><b>Stav krabičiek a merania</b><small>Otvorí sa vo vlastnom okne</small></span><button class="tl" onclick={() => urob('zberac', { urob: 'otvor' })}><Ikona meno="okno" v={18} />Otvoriť okno zberača</button></div>
    </section>
    {/if}
    <section><h2>Testovací režim</h2>
      <label class="riadok"><span><b>Vymyslené údaje namiesto tvojich</b><small>{test ? 'Zapnutý. Po vypnutí uvidíš svoje stanice a filmy presne tak, ako predtým.' : 'Na vyskúšanie programu. Tvoje IPTV, sťahovanie aj prenos medzi počítačmi sa odpoja, nič sa nezmaže. Rozrobené sťahovania sa pozastavia.'}</small></span><input type="checkbox" role="switch" checked={test} disabled={prepina} onchange={async (e) => { const ano = e.currentTarget.checked; prepina = true; await testovaciRezim(ano); prepina = false }} /></label>
    </section>
    <p class="male tlmene">ORCHIDEA {app.stav?.verzia}</p>
  {/if}
</div>

<style>
  .stranka { height: 100%; } h1 { margin-bottom: 20px; } section { max-width: 940px; margin-bottom: 26px; } h2 { margin-bottom: 10px; }
  .riadok { display: flex; align-items: center; gap: 24px; padding: 14px 18px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); min-height: 66px; } h2 + .riadok { border-radius: 14px 14px 0 0; } .riadok:last-child { border-radius: 0 0 14px 14px; } h2 + .riadok:last-child { border-radius: 14px; }
  .riadok > span { flex: 1; } .riadok b { display: block; font-weight: 680; } small { display: block; font-size: 14px; color: var(--text-2); } .cesta { user-select: text; overflow-wrap: anywhere; } .hore { align-items: flex-start; }
  .pozn { min-height: 0; font-size: 14px; color: var(--text-2); }
  .ma { display: flex; align-items: center; gap: 5px; color: var(--dobre); font-weight: 650; }
  .kod { font: 800 24px var(--pismo-titul); letter-spacing: 0.08em; user-select: text; } .chyba { color: var(--zle); font-weight: 650; }
  .segment { display: flex; padding: 3px; border-radius: 11px; background: var(--plocha-2); } .segment button { height: 34px; padding: 0 15px; border-radius: 9px; font-weight: 650; font-size: 14px; color: var(--text-2); } .segment [aria-pressed='true'] { background: var(--akcent); color: var(--na-akcente); }
  .farby { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; } .farby button { display: flex; align-items: center; gap: 8px; height: 38px; padding: 0 14px 0 9px; border-radius: 19px; font-weight: 650; font-size: 14px; } .farby i { width: 22px; height: 22px; border-radius: 50%; background: var(--akcent); } .farby [aria-pressed='true'] { box-shadow: inset 0 0 0 2.5px var(--akcent); }
  .krok { display: flex; align-items: center; border-radius: 11px; background: var(--plocha-2); } .krok button { width: 40px; height: 38px; text-align: center; font-size: 19px; font-weight: 700; } .krok output { min-width: 62px; text-align: center; font-weight: 700; }
  ol { margin: 0; padding: 0; list-style: none; } ol li { display: flex; align-items: center; gap: 9px; height: 32px; font-weight: 600; } ol button { padding: 5px; color: var(--text-2); } .vyssie { transform: rotate(180deg); } ol li:has(select) { height: 44px; } ol select { padding-right: 14px; }
  .kluc { display: flex; gap: 8px; } .kluc input { width: 250px; height: 38px; padding: 0 13px; border: 1.5px solid var(--ciara-2); border-radius: 10px; background: var(--pozadie); } .tl:disabled { opacity: 0.45; }
  input[role='switch'] { appearance: none; position: relative; width: 50px; height: 28px; margin: 0; border-radius: 14px; background: var(--ciara-2); cursor: pointer; transition: background-color 0.15s; } input[role='switch']::after { content: ''; position: absolute; inset: 3px auto 3px 3px; width: 22px; border-radius: 50%; background: #fff; transition: transform 0.15s; } input[role='switch']:checked { background: var(--akcent); } input[role='switch']:checked::after { transform: translateX(22px); }
</style>
