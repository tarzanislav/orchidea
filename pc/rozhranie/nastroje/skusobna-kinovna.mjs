/* Karta Kinovny pre skúšobný most: vymyslené tituly v tvare príkazov `kn_*` (typy sú v src/program/most.ts).
 * V režime `navrh` tie isté tituly ako v klikacom návrhu, inak 14 000 filmov a 2 000 seriálov; žánre vtedy zoznam nemá, ako skutočný server.
 * `bezkn` = Kinovna nie je pripojená; Pripojiť ukáže kód a po ôsmich sekundách sa „potvrdí“. Podrobnosti prídu až po chvíli a udalosti, ako naozaj. */
export function kinovna({ U, NAVRH, A, B, C, nahoda, cisty, kresli, svg, minuty, zmena, stopy }) {
  const SLABE = { stav: 'nic', popis: null, podiel: null, stiahnute: false, stiahnute_inde: false }
  const vlastne = () => ({ pozrete: false, rozpozerane: null, zostava_min: null, oblubene: false, chcem: false, nepozretych: null })
  const zaklad = (kluc, druh, nazov) => ({ kluc, druh, nazov, podnazov: null, serial: null, seria: null, diel: null, rok: null, zaner: null, hodnotenie: null, kvalita: [], plagat: true, siroky: true, zamknute: false, kinovna: null, ...vlastne(), ...SLABE })
  const vytvor = (druh, pocet, o) => Array.from({ length: pocet }, (_, i) => { const r = (k) => nahoda(i * 7 + k + o), p = r(6); return { t: { ...zaklad(`${druh[0]}k${i}`, druh, A[Math.floor(r(1) * A.length)] + ' ' + B[Math.floor(r(2) * B.length)] + C[Math.floor(r(3) * C.length)]), rok: r(4) < 0.04 ? null : 1950 + Math.floor(r(5) * 77), hodnotenie: r(8) < 0.1 ? null : Math.round(r(9) * 60 + 35) / 10, kvalita: [['1080p'], ['4K', 'HDR'], ['720p'], ['4K', 'Dolby Vision', 'Atmos'], ['1080p', '5.1']][Math.floor(r(7) * 5)], plagat: r(10) > 0.05, zamknute: i % 401 === 9, pozrete: i % 23 === 5, oblubene: i % 211 === 3, chcem: i % 307 === 4, rozpozerane: p < 0.0015 ? 0.4 : null, zostava_min: p < 0.0015 && druh === 'film' ? 58 : null, nepozretych: druh === 'serial' ? 9 : null } } })
  const zNavrhu = (druh) => U.tituly.filter((x) => x.druh === druh && U.vZdroji(x, 'Kinovna')).map((x, i) => ({ x, p: U.podrobnosti(x), t: { ...zaklad(`${druh[0]}k${i}`, druh, x.nazov), rok: x.rok, zaner: x.zaner.join(', '), hodnotenie: x.hodnotenie, kvalita: x.kvalita.split(/ (.+)/).filter(Boolean), pozrete: !!x.videl, chcem: !!x.chcem, rozpozerane: x.priebeh ?? null, zostava_min: x.zostava ? minuty(x.zostava) / 60 : null, nepozretych: druh === 'serial' ? 5 : null } }))
  const T = NAVRH ? { film: zNavrhu('film'), serial: zNavrhu('serial') } : { film: vytvor('film', 14000, 500000), serial: vytvor('serial', 2000, 900000) }
  const PODLA = new Map([...T.film, ...T.serial].map((z) => [z.t.kluc, z]))
  const najdi = (k) => PODLA.get(k) ?? (() => { throw new Error('titul v Kinovni nie je') })()
  const serialZ = (k) => najdi('s' + k.slice(1).split('.')[0])
  const zanre = (z) => z.x?.zaner ?? ['Dráma', 'Krimi']

  /* série a diely; diely ďalších sérií až po `kn_seria` */
  const SERIE = new Map(), nacitane = new Set(), znamy = new Set()
  function serie(z) {
    const id = z.t.kluc.slice(1)
    if (!SERIE.has(id)) SERIE.set(id, Array.from({ length: z.x?.sezony ?? 1 + (+id.slice(1) % 6) }, (_, s) => ({ kluc: `r${id}.${s + 1}`, cislo: s + 1, nazov: `${s + 1}. séria`, diely: U.diely.map(([nazov, dlzka, podiel], d) => { const v = z.t.pozrete || s < 1 ? 1 : s > 1 ? 0 : podiel; return { ...SLABE, kluc: `d${id}.${s + 1}-${d + 1}`, cislo: d + 1, nazov, dlzka_s: minuty(dlzka), opis: d % 4 === 3 ? null : 'Vlak odchádza o hodinu skôr a nikto nevie prečo. V kupé ostal len kabát a lístok bez dátumu.', obrazok: d !== 6, dostupny: !(s > 1 && d > 5), pozrete: v === 1, rozpozerane: v > 0 && v < 1 ? v : null, zostava_min: v > 0 && v < 1 ? 35 : null } }) })))
    return SERIE.get(id)
  }
  const vsetkyDiely = (z) => serie(z).flatMap((s) => s.diely.map((d) => ({ s, d })))
  const naRade = (z) => vsetkyDiely(z).find(({ d }) => !d.pozrete && d.dostupny) ?? vsetkyDiely(z)[0]
  const seria = (s, ukaz) => ({ ...s, nepozretych: s.diely.filter((d) => !d.pozrete && d.dostupny).length, nacitane: ukaz, diely: ukaz ? s.diely : [] })
  const menoDielu = ({ s, d }) => `${s.cislo}. séria, ${d.cislo}. diel${d.nazov ? ` · ${d.nazov}` : ''}`
  const dielTitul = (z, x) => ({ ...zaklad(x.d.kluc, 'diel', z.t.nazov), podnazov: menoDielu(x), serial: z.t.kluc, seria: x.s.cislo, diel: x.d.cislo, plagat: false, pozrete: x.d.pozrete, rozpozerane: x.d.rozpozerane, zostava_min: x.d.zostava_min })

  /* pripojenie */
  let S = { server: 'kinovna.skuska', sparovana: !process.argv.includes('bezkn'), kod: null, kodDo: 0, sprava: null }, casovac
  if (!S.sparovana) S.server = null
  const stav = () => { const s = S.kod ? Math.max(0, Math.round((S.kodDo - Date.now()) / 1000)) : null; return { stav: S.sparovana ? 'pripojene' : S.kod ? 'caka' : S.sprava ? 'chyba' : 'nepripojene', server: S.server, sparovana: S.sparovana, kod: S.kod, plati_min: s && Math.ceil(s / 60), plati_s: s, sprava: S.sprava, nacitava: false, filmov: S.sparovana ? T.film.length : 0, serialov: S.sparovana ? T.serial.length : 0, poziadavky: { zoznam: 1, podrobnosti: 3, obrazky: 64, prehravanie: 0, ostatne: 2, odmietnute: 0 } } }
  const pripoj = ({ adresa }) => { clearTimeout(casovac); if (adresa === 'zle') S = { ...S, kod: null, sprava: 'Na server Kinovny sa nedá pripojiť. Skontroluj adresu.' }; else { S = { ...S, kod: 'LIPA-4207', kodDo: Date.now() + 600000, sprava: null }; casovac = setTimeout(() => { S = { ...S, kod: null, sparovana: true, server: 'kinovna.skuska' }; zmena() }, 8000) } zmena(); return null }
  const zrus = () => { clearTimeout(casovac); S = { ...S, kod: null, sprava: null }; zmena(); return null }
  const odpoj = () => { S = { server: null, sparovana: false, kod: null, kodDo: 0, sprava: null }; zmena(); return null }

  /* knižnica */
  const druhy = (d) => (d ? T[d] : [...T.film, ...T.serial])
  const MOJE = { oblubene: (t) => t.oblubene, chcem: (t) => t.chcem, rozpozerane: (t) => t.rozpozerane !== null, pozrete: (t) => t.pozrete }
  function vyber({ druh, kategoria, moje, hladat, radenie = '', zanre: zz = [], kvalita = [], od_roku, do_roku, nevidene }) {
    const h = cisty(hladat ?? '').split(/\s+/).filter(Boolean), chce = [...zz, ...(kategoria ? [kategoria] : [])]
    if (h[0] === 'chyba') throw new Error('Server Kinovny teraz neodpovedá. Skontroluj internet a skús to znova.')
    const z = druhy(druh).filter((x) => { const t = x.t, m = h.length ? cisty(t.nazov) : ''; return (!moje || MOJE[moje](t)) && h.every((s) => m.includes(s)) && (!chce.length || zanre(x).some((g) => chce.includes(g))) && (!kvalita.length || t.kvalita.some((k) => kvalita.includes(k))) && (!od_roku || t.rok >= od_roku) && (!do_roku || (t.rok && t.rok <= do_roku)) && !(nevidene && t.pozrete) })
    const naopak = radenie.endsWith('-'), r = radenie.replace('-', ''), cislo = ({ t }) => (t[r] === null ? 1e9 : naopak ? t[r] : -t[r])
    if (r === 'nazov') { const n = new Map(z.map((x) => [x, cisty(x.t.nazov)])); z.sort((a, b) => (n.get(a) < n.get(b) ? -1 : n.get(a) > n.get(b) ? 1 : 0)); if (naopak) z.reverse() } else if (r === 'rok' || r === 'hodnotenie') z.sort((a, b) => cislo(a) - cislo(b)); else if (naopak) z.reverse()
    return z.map((x) => x.t)
  }
  const pocty = (v) => [...v.reduce((m, k) => m.set(k, (m.get(k) ?? 0) + 1), new Map())].map(([id, pocet]) => ({ id, pocet })).sort((a, b) => b.pocet - a.pocet)
  const ZOZNAMY = [{ id: 'z1', druh: 'oblubene', nazov: 'Obľúbené' }, { id: 'z2', druh: 'chcem', nazov: 'Chcem vidieť' }, { id: 'z3', druh: 'vlastny', nazov: 'Na chatu' }].map((z) => ({ ...z, vlastny: true, smie_upravit: true, majitel: null, zdielany: false }))
  const OBSAH = { z3: [T.film[1], T.serial[1], T.film[3]].map((z) => z.t.kluc) }
  const obsah = (z) => (z.druh === 'vlastny' ? (OBSAH[z.id] ??= []).map((k) => (k[0] === 'd' ? dielTitul(serialZ(k), vsetkyDiely(serialZ(k)).find((x) => x.d.kluc === k)) : najdi(k).t)) : druhy().map((x) => x.t).filter(MOJE[z.druh]))
  let dalsi = 4

  function detail(z) {
    const { t, x, p } = z, film = t.druh === 'film', i = +t.kluc.slice(2), rade = film ? null : naRade(z)
    const herci = p?.herci ?? [['Adam Nikto', 'strážca'], ['Eva Lipová', 'kapitánka'], ['Peter Brezový', null]]
    const stopa = (id, m) => { const [jazyk, k] = m.split(' '); return { id, jazyk: null, meno: jazyk, podrobnosti: k ? `${k} · AC-3` : 'AAC', prevod: false } }
    const verzie = (p?.verzie ?? [{ nazov: t.kvalita[0], kvalita: `${t.kvalita.join(' ')}, HEVC`, gb: 7.4, zvuk: ['slovenčina 5.1', 'angličtina 7.1'], titulky: ['slovenčina', 'čeština'], subor: 'mkv' }]).map((v, n) => ({ id: `v${n + 1}`, nazov: v.nazov, kvalita: v.kvalita.replaceAll(', ', ' · '), subor: v.subor, bajtov: Math.round(v.gb * 1e9), dlzka_s: 6000, predvolena: !n, dostupna: true, zvuk: v.zvuk.map((m, k) => stopa(k + 1, m)), titulky: v.titulky.map((meno) => ({ jazyk: /^slov/.test(meno) ? 'sk' : 'cs', meno, podrobnosti: 'SRT' })) }))
    if (rade) nacitane.add(rade.s.kluc)
    return { nacitava: false, ...t, zaner: zanre(z).join(', '), povodny: p ? p.original : i % 3 ? null : 'The Quiet Original', opis: x?.popis ?? (i % 7 === 6 ? null : 'Strážca opusteného majáka zachytí volanie lode, ktorá sa podľa záznamov potopila pred štyridsiatimi rokmi.'), zanre: zanre(z), dlzka_s: film ? (x ? minuty(x.dlzka) : 5400 + (i % 50) * 60) : null, vek: p?.vek ?? '12', krajina: null, rezia: p?.rezia ?? 'Jana Vymyslená', scenar: p?.scenar ?? null, hudba: p?.hudba ?? null, kamera: p?.kamera ?? null, herci: herci.map((h) => h[0]), obsadenie: herci.map(([meno, postava]) => ({ meno, postava })), pozadie: true, verzie: film ? verzie : [], zoznamy: Object.keys(OBSAH).filter((k) => OBSAH[k].includes(t.kluc)), podobne: x ? T[t.druh].filter((y) => y !== z && zanre(y).some((g) => zanre(z).includes(g))).slice(0, 12).map((y) => y.t) : [], serie: film ? [] : serie(z).map((s) => seria(s, nacitane.has(s.kluc))), ...(film ? {} : { seria: rade.s.cislo, pokracovat: rade.d.kluc }) }
  }
  const kreslenie = (z, n) => 'data:image/svg+xml,' + encodeURIComponent(kresli(z.x.scena, z.x.paleta, n).replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" '))
  const obrazok = (k, w, h) => { const z = k[0] === 'd' ? serialZ(k) : najdi(k), d = k[0] === 'd' ? +k.split('-')[1] : 0; return z.x ? kreslenie(z, 3 + d) : svg(k, w, h) }
  /** Prvý raz príde len to, čo je známe, a o chvíľu udalosť. */
  const naskor = (k, hotove, zatial) => { if (znamy.has(k)) return hotove(); setTimeout(() => { znamy.add(k); zmena() }, 500); return zatial }
  const ciele = (k) => (k[0] === 'd' ? [vsetkyDiely(serialZ(k)).find((x) => x.d.kluc === k).d] : k[0] === 'r' ? serie(serialZ(k)).find((s) => s.kluc === k).diely : [najdi(k).t, ...(k[0] === 's' ? serie(najdi(k)).flatMap((s) => s.diely) : [])])
  const UPRAVY = { novy: ({ nazov }) => { ZOZNAMY.push({ id: `z${dalsi++}`, druh: 'vlastny', nazov, vlastny: true, smie_upravit: true, majitel: null, zdielany: false }) }, premenuj: ({ id, nazov }) => { ZOZNAMY.find((z) => z.id === id).nazov = nazov }, zmaz: ({ id }) => { ZOZNAMY.splice(ZOZNAMY.findIndex((z) => z.id === id), 1); delete OBSAH[id] }, pridaj: ({ id, kluc }) => { UPRAVY.odober({ id, kluc }); OBSAH[id].push(kluc) }, odober: ({ id, kluc }) => { OBSAH[id] = (OBSAH[id] ?? []).filter((k) => k !== kluc) }, poradie: ({ id, kluce }) => { OBSAH[id] = kluce } }

  const P = {
    kn_kategorie: ({ druh }) => { const z = druhy(druh), n = (m) => z.filter((x) => MOJE[m](x.t)).length, roky = z.map((x) => x.t.rok).filter(Boolean), g = NAVRH ? pocty(z.flatMap(zanre)) : null; return { nacitava: false, vsetky: z.length, kategorie: (g ?? []).map((x) => ({ ...x, meno: x.id })), oblubene: n('oblubene'), chcem: n('chcem'), rozpozerane: n('rozpozerane'), pozrete: n('pozrete'), moznosti: { zanre: g, kvalita: pocty(z.flatMap((x) => x.t.kvalita)), krajiny: null, jazyky: null, zvuk: null, titulky: null, roky: [roky.reduce((a, b) => Math.min(a, b)), roky.reduce((a, b) => Math.max(a, b))] } } },
    kn_zoznam: ({ zoznam, od = 0, pocet = 60, ...v }) => { if (zoznam) return naskor(zoznam, () => { const z = obsah(ZOZNAMY.find((x) => x.id === zoznam)); return { nacitava: false, celkom: z.length, polozky: z.slice(od, od + pocet) } }, { nacitava: true, celkom: 0, polozky: [] }); const z = vyber(v), filmov = z.filter((t) => t.druh === 'film').length, pismena = []; if (v.radenie?.startsWith('nazov') && !od) z.forEach((t, i) => { const p = /[a-z]/.test(cisty(t.nazov)[0]) ? cisty(t.nazov)[0].toUpperCase() : '#'; if (!pismena.some((x) => x[0] === p)) pismena.push([p, i]) }); return { nacitava: false, celkom: z.length, filmov, serialov: z.length - filmov, polozky: z.slice(od, od + pocet), ...(pismena.length ? { pismena } : {}) } },
    kn_nahodne: ({ pocet = 1, ...v }) => { const z = vyber(v), polozky = []; const n = Math.min(z.length, pocet, 20); while (polozky.length < n) { const t = z[Math.floor(Math.random() * z.length)]; if (!polozky.includes(t)) polozky.push(t) } return { nacitava: false, celkom: z.length, polozky } },
    kn_plagaty: ({ kluce, tvar, mam = [] }) => Object.fromEntries(kluce.filter((k) => !mam.includes(k)).map((k) => [k, tvar === 'siroky' || k[0] === 'd' ? obrazok(k, 480, 270) : obrazok(k, 200, 300)])),
    kn_detail: ({ kluc }) => naskor(kluc, () => detail(najdi(kluc)), { nacitava: true, titul: najdi(kluc).t }),
    kn_seria: ({ kluc }) => { const s = serie(serialZ(kluc)).find((x) => x.kluc === kluc); return naskor(kluc, () => { nacitane.add(kluc); return { nacitava: false, serie: [seria(s, true)] } }, { nacitava: true, serie: [seria(s, false)] }) },
    kn_pozadie: ({ kluc }) => ({ nacitava: false, obrazok: obrazok(kluc, 1280, 720) }),
    kn_oznac: ({ kluc, co, ano = true }) => { for (const c of co === 'pozrete' ? ciele(kluc) : ciele(kluc).slice(0, 1)) { c[co] = ano; if (co === 'pozrete') c.rozpozerane = c.zostava_min = null } zmena(); return null },
    kn_prehlad: () => naskor('prehlad', () => { const filmy = T.film.filter((z) => z.t.rozpozerane !== null).slice(0, 8), serialy = T.serial.filter((z) => z.t.rozpozerane !== null || z.t.chcem).slice(0, 12), diely = serialy.map((z) => dielTitul(z, naRade(z))); return { nacitava: false, chyba: null, pokracovat: [...diely.filter((d) => d.rozpozerane), ...filmy.map((z) => z.t)], dalsie: diely.filter((d) => !d.rozpozerane), filmy: T.film.slice(0, 20).map((z) => z.t), serialy: T.serial.slice(0, 20).map((z) => z.t), chcem: druhy().map((z) => z.t).filter((t) => t.chcem).slice(0, 20) } }, { nacitava: true, chyba: null, pokracovat: [], dalsie: [], filmy: T.film.slice(0, 20).map((z) => z.t), serialy: T.serial.slice(0, 20).map((z) => z.t), chcem: [] }),
    kn_zoznamy: () => naskor('zoznamy', () => ({ nacitava: false, zoznamy: ZOZNAMY.map((z) => ({ ...z, pocet: obsah(z).length })) }), { nacitava: true, zoznamy: [] }),
    kn_zoznam_uprav: ({ urob, ...v }) => { UPRAVY[urob](v); zmena(); return null },
  }
  const pripojena = (f) => (v) => { if (!S.sparovana) throw new Error('Najprv pripoj Kinovnu.'); return f(v) }
  const spojenie = { kn_stav: stav, kn_pripoj: pripoj, kn_zrus: zrus, kn_odpoj: odpoj, kinovna_sparuj: pripoj, kinovna_zrus: zrus, kinovna_odhlas: odpoj }

  /** Čo hrá prehrávač po `{ druh: 'kn_film' | 'kn_diel', kluc }`. */
  function dielo({ druh, kluc }) {
    if (druh === 'kn_film') { const { t, x } = najdi(kluc), ms = (x ? minuty(x.dlzka) : 5400) * 1000; return { nazov: t.nazov, podnazov: t.rok && String(t.rok), trvanie_ms: ms, od: (t.rozpozerane ?? 0) * ms, stopy: stopy(true), zaver: { od_ms: ms - 240000, do_ms: ms } } }
    const z = serialZ(kluc), v = vsetkyDiely(z).filter((x) => x.d.dostupny), i = v.findIndex((x) => x.d.kluc === kluc), ms = v[i].d.dlzka_s * 1000, sused = (x) => (x ? { nazov: menoDielu(x), co: { druh: 'kn_diel', kluc: x.d.kluc } } : null)
    return { nazov: z.t.nazov, podnazov: menoDielu(v[i]), trvanie_ms: ms, od: (v[i].d.rozpozerane ?? 0) * ms, stopy: stopy(true), predosly: sused(v[i - 1]), dalsi: sused(v[i + 1]), uvod: { od_ms: 40000, do_ms: 100000 }, zaver: { od_ms: ms - 60000, do_ms: ms } }
  }
  return { prikazy: { ...spojenie, ...Object.fromEntries(Object.entries(P).map(([k, f]) => [k, pripojena(f)])) }, stav, dielo }
}
