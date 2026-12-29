// SPDX-License-Identifier: Apache-2.0
// Stránka len posiela príkazy a kreslí stav; polohu si medzi hláseniami dopočíta sama.
'use strict'

const $ = (id) => document.getElementById(id)
const posli = (urob, hodnota) => window.__TAURI__.core.invoke('prehravac', { urob, hodnota })

const HRAJ = 'M7 4.5v15a1 1 0 0 0 1.5.86l12-7.5a1 1 0 0 0 0-1.72l-12-7.5A1 1 0 0 0 7 4.5z'
const STOJ = 'M7 4h3.5a.5.5 0 0 1 .5.5v15a.5.5 0 0 1-.5.5H7a.5.5 0 0 1-.5-.5v-15A.5.5 0 0 1 7 4zm6.5 0H17a.5.5 0 0 1 .5.5v15a.5.5 0 0 1-.5.5h-3.5a.5.5 0 0 1-.5-.5v-15a.5.5 0 0 1 .5-.5z'

let s = { stav: 'nic', poloha_ms: 0, trvanie_ms: null, zvuky: [], titulky: [], texty: [] }
let prijate = 0
let tahane = false
let skryt = 0
let dalsi = 0

function cas(ms) {
  const c = Math.max(0, Math.floor(ms / 1000))
  const [h, m, sek] = [Math.floor(c / 3600), Math.floor(c / 60) % 60, String(c % 60).padStart(2, '0')]
  return h ? `${h}:${String(m).padStart(2, '0')}:${sek}` : `${m}:${sek}`
}

function poloha() {
  const p = s.poloha_ms + (s.stav === 'hra' ? performance.now() - prijate : 0)
  return Math.min(p, s.trvanie_ms ?? p)
}

/** Naplní výber stôp; pri menšom počte než `aspon` ho skryje. */
function ponuka(obal, vyber, stopy, aspon) {
  $(obal).hidden = stopy.length < aspon
  $(vyber).replaceChildren(...stopy.map((z) => {
    const o = new Option([z.meno, z.podrobnosti].filter(Boolean).join(' · '), z.id)
    o.selected = z.oznacena
    return o
  }))
}

/** Volá motor pri každej zmene. */
function stav(novy) {
  s = novy
  prijate = performance.now()
  const chyba = s.stav === 'chyba'
  document.body.classList.toggle('prazdna', chyba || s.stav === 'nic')
  $('nadpis').textContent = chyba ? 'Tento súbor sa nepodarilo prehrať' : 'Pustite si vlastný film'
  if (chyba) $('text').textContent = s.chyba
  const hra = s.stav === 'hra' || s.stav === 'nacitava'
  $('ikona').setAttribute('d', hra ? STOJ : HRAJ)
  $('hraj').setAttribute('aria-label', hra ? 'Pozastaviť' : 'Prehrať')
  $('trvanie').textContent = s.trvanie_ms ? cas(s.trvanie_ms) : ''
  $('os').max = s.trvanie_ms ?? 0
  $('os').disabled = !s.trvanie_ms

  ponuka('zvuky', 'zvuk', s.zvuky, 2)
  ponuka('titulky', 'titulok', s.titulky.length ? [{ id: '', meno: 'bez titulkov' }, ...s.titulky] : [], 1)

  $('oznam').hidden = !s.upozornenie
  $('oznam').textContent = s.upozornenie ?? ''
  $('u-obraz').textContent = s.obraz ?? 'bez obrazu'
  $('u-zobrazene').textContent = s.zobrazenych
  $('u-vynechane').textContent = s.vynechanych
  $('u-zvuk').textContent = s.podteceni
  const ms = (x) => `${(x ?? 0).toFixed(1).replace('.', ',')} ms`
  $('u-dekodovanie').textContent = ms(s.dekodovanie_ms)
  $('u-kreslenie').textContent = ms(s.kreslenie_ms)
  const zaloha = s.karta_zlyhala ? ` (karta zlyhala: ${s.karta_zlyhala})` : ''
  $('u-dekoduje').textContent = !s.obraz ? '–' : s.dekoduje_karta ? 'grafická karta' : `procesor${zaloha}`
  const v = [...(s.vynechania ?? []), ...(s.prerusenia ?? []).map((x) => ({ ...x, zvuk: true }))]
  $('u-vynechania').hidden = !v.length
  $('u-vynechania').replaceChildren(...v.map((x) => {
    const li = document.createElement('li')
    li.textContent = `${cas(x.poloha_ms)} · ${x.zvuk ? 'zvuk stíchol' : ''} ${x.snimok}× · ${x.dovod} (${x.medzera_ms} ms)`
    return li
  }))
  kresli()
  titulky()
  // titulky musia byť nad ovládaním, nech má koľkokoľvek riadkov
  document.documentElement.style.setProperty('--lista', `${$('lista').offsetHeight}px`)
  if (s.stav !== posledny) zobud()
  posledny = s.stav
}
let posledny = ''

/** Ukáže, čo má byť práve vidno, a zobudí sa až pri najbližšej zmene. */
function titulky() {
  clearTimeout(dalsi)
  const p = poloha()
  const teraz = s.texty.filter((t) => t.od_ms <= p && p < t.do_ms)
  for (const [kde, hore] of [['text-hore', true], ['text-dole', false]]) {
    const riadky = teraz.filter((t) => t.hore === hore)
    $(kde).textContent = riadky.map((t) => t.text).join('\n')
    $(kde).style.fontStyle = riadky.length && riadky.every((t) => t.kurziva) ? 'italic' : ''
  }
  if (s.stav !== 'hra') return
  const casy = s.texty.flatMap((t) => [t.od_ms, t.do_ms]).filter((c) => c > p)
  if (casy.length) dalsi = setTimeout(titulky, Math.min(...casy) - p + 1)
}

function kresli() {
  const p = tahane ? Number($('os').value) : poloha()
  $('cas').textContent = cas(p)
  if (!tahane) $('os').value = p
}

/** Ovládanie sa pri prehrávaní po troch sekundách bez pohybu skryje. */
function zobud() {
  document.body.classList.remove('ticho')
  clearTimeout(skryt)
  if (s.stav === 'hra') {
    skryt = setTimeout(() => {
      document.body.classList.add('ticho')
      rytmus()
    }, 3000)
  }
  rytmus()
}

const prepni = () => posli(s.stav === 'hra' || s.stav === 'nacitava' ? 'pozastavit' : 'pokracovat')

$('vyber').onclick = $('iny').onclick = () => {
  $('roh').setAttribute('aria-pressed', false)
  $('tvar').value = '0'
  posli('prehrat')
}
$('hraj').onclick = prepni
$('cela').onclick = () => posli('cela_obrazovka')
$('hlasitost').oninput = (e) => posli('hlasitost', Number(e.target.value))
$('zvuk').onchange = (e) => posli('stopa_zvuku', Number(e.target.value))
$('titulok').onchange = (e) => posli('stopa_titulkov', e.target.value === '' ? null : Number(e.target.value))
$('os').oninput = () => { tahane = true; kresli() }
$('os').onchange = (e) => {
  tahane = false
  posli('posun_na', Number(e.target.value))
}
$('tvar').onchange = (e) => posli('pomer', Number(e.target.value))
$('roh').onclick = () => {
  const roh = $('roh').getAttribute('aria-pressed') !== 'true'
  $('roh').setAttribute('aria-pressed', roh)
  posli('do_rohu', roh ? 1 : 0)
}
$('ukaz-udaje').onclick = () => {
  const ukaz = $('udaje').hidden
  $('udaje').hidden = !ukaz
  $('ukaz-udaje').setAttribute('aria-pressed', ukaz)
}

// skúška grafickej karty je len v programe, ktorý ju má
let ukazky = []
$('karta').hidden = !window.KARTA
if (window.KARTA) $('text').textContent = 'Vie filmy s obrazom H.264 a s vhodnou grafickou kartou aj HEVC.'
$('k-spusti').onclick = () => {
  ukazky = []
  $('k-zoznam').replaceChildren()
  $('k-zoznam').hidden = false
  $('k-kopiruj').hidden = $('k-spat').hidden = true
  document.body.classList.add('skusa')
  $('k-sprava').textContent = 'Skúšam, trvá to najviac minútu…'
  window.__TAURI__.core.invoke('skuska_karty')
}
const BEZ_KARTY = 'Počítač nemá grafickú kartu alebo jej ovládač.'
const ktora = (u) => `${u.karta}. grafická karta${u.karta === 1 ? ' (kreslí obrazovku)' : ''}`
/** Volá motor po každej ukážke; `null` = koniec. */
function ukazka(u) {
  if (u) {
    if (u.kariet > 1 && ukazky.at(-1)?.karta !== u.karta) {
      const nadpis = document.createElement('li')
      nadpis.className = 'ktora'
      nadpis.textContent = ktora(u)
      $('k-zoznam').append(nadpis)
    }
    ukazky.push(u)
    const [riadok, meno, vysledok] = ['li', 'span', 'b'].map((x) => document.createElement(x))
    meno.textContent = u.meno
    vysledok.textContent = u.vysledok
    riadok.classList.toggle('zle', !u.dobre)
    riadok.append(meno, vysledok)
    $('k-zoznam').append(riadok)
    riadok.scrollIntoView({ block: 'nearest' })
    return
  }
  const karty = Object.values(Object.groupBy(ukazky, (x) => x.karta))
  const sucet = (k) => `v poriadku ${k.filter((x) => x.dobre).length} z ${k.length}`
  $('k-sprava').textContent = !karty.length ? BEZ_KARTY
    : `Hotovo: ${karty.map((k) => (karty.length > 1 ? `${k[0].karta}. karta ` : '') + sucet(k)).join(', ')}.`
  $('k-kopiruj').hidden = $('k-spat').hidden = false
  $('k-kopiruj').focus()
}
$('k-spat').onclick = () => document.body.classList.remove('skusa')
$('k-kopiruj').onclick = async () => {
  const riadky = ukazky.flatMap((u, i) => [
    ...(u.kariet > 1 && ukazky[i - 1]?.karta !== u.karta ? [ktora(u)] : []),
    `${u.meno}: ${u.vysledok}, ${u.ms.toFixed(1)} ms na snímku`,
  ])
  if (!riadky.length) riadky.push(BEZ_KARTY)
  try {
    await navigator.clipboard.writeText(['ORCHIDEA – skúška grafickej karty', ...riadky].join('\n'))
    $('k-sprava').textContent = 'Výsledok je skopírovaný, stačí ho vložiť do chatu.'
  } catch {
    $('k-sprava').textContent = 'Kopírovanie sa nepodarilo, prosím prepíšte riadky, ktoré nie sú v poriadku.'
  }
}

addEventListener('mousemove', zobud)
addEventListener('contextmenu', (e) => e.preventDefault())
document.body.addEventListener('dblclick', (e) => { if (e.target === document.body) posli('cela_obrazovka') })
document.body.addEventListener('click', (e) => { if (e.target === document.body && s.stav !== 'nic') prepni() })
addEventListener('keydown', (e) => {
  const klaves = {
    ' ': prepni,
    ArrowLeft: () => posli('posun_o', -10000),
    ArrowRight: () => posli('posun_o', 10000),
    f: () => posli('cela_obrazovka'),
    F11: () => posli('cela_obrazovka'),
  }[e.key]
  if (!klaves || document.body.classList.contains('prazdna')) return
  e.preventDefault()
  zobud()
  klaves()
})

/** Čísla v okne Údaje: záťaž odvtedy, čo sa ukazovali naposledy. */
async function udaje() {
  const z = await window.__TAURI__.core.invoke('zataz')
  const p = (x) => `${x.toFixed(1).replace('.', ',')} %`
  if (z.procesor !== null) $('u-procesor').textContent = `${p(z.procesor)}, z toho stránka ${p(z.stranka)}`
  $('u-karta').textContent = z.kreslenie === null
    ? 'nemeria sa' : `kreslenie ${p(z.kreslenie)}, dekódovanie ${p(z.dekodovanie)}`
  posli('stav')
}

// Stránka tiká, len kým je ovládanie vidno a film hrá. Skrytá stránka nerobí nič, ani keď sú údaje zapnuté.
let hodiny = 0
let tikov = 0
function rytmus() {
  const treba = s.stav === 'hra' && !document.body.classList.contains('ticho')
  if (treba === hodiny > 0) return
  clearInterval(hodiny)
  hodiny = !treba ? 0 : setInterval(() => {
    kresli()
    if (++tikov % 4 === 0 && !$('udaje').hidden) udaje()
  }, 250)
}

// kým sa stránka načítala, film už mohol začať
posli('stav')
