/* Karta LÝRA pre skúšobný most: vymyslená hudba a rádiá v tvare príkazov `ly_*` (typy sú v src/program/most.ts).
 * V režime `navrh` tie isté albumy a rádiá ako v klikacom návrhu, inak 1 600 albumov a 20 000 skladieb od 300 interpretov.
 * `bezhudby` = žiadny priečinok; Vybrať priečinok ho hneď pridá a šesť sekúnd ho „číta“. Obaly prídu až po chvíli a udalosti, ako naozaj.
 * Vlastné rádio s adresou, v ktorej je „zle“, skončí po overení chybou. Každá 97. skladba bez `navrh` sa nedá prehrať a rad ju preskočí. */
export function lyra({ U, NAVRH, A, B, nahoda, cisty, kresli, svg, zmena, pusti, poloha, udalost }) {
  const NAZVY = ['Most cez hmlu', 'Ranná električka', 'Dve okná', 'Posledný lampár', 'Vetrík od rieky', 'Sklenený dážď', 'Kto to klope', 'Nočná zmena', 'Papierové lode', 'Tichá pošta', 'Čierny čaj', 'Modré schody', 'Šepot', 'Žltá ulica', 'Chodník', 'Ľadový kvet']
  const ZANRE = ['Rock', 'Jazz', 'Elektronická', 'Folk', 'Vážna hudba', 'Pop', 'Ambient', 'Filmová hudba'], KVALITA = ['FLAC 16/44', 'MP3 320', 'FLAC 24/96', 'AAC 256', 'MP3 192', 'Opus 160']
  const ALBUMY = [], SKLADBY = [], INTERPRETI = new Map()
  const interpret = (nazov) => { if (!INTERPRETI.has(nazov)) INTERPRETI.set(nazov, { kluc: `i${INTERPRETI.size}`, nazov }); return INTERPRETI.get(nazov).kluc }
  function album({ nazov, autor, rok, zaner, kvalita, skladby, x = null, obal = true, vyberovka = false }) {
    const a = { kluc: `a${ALBUMY.length}`, nazov, interpret: autor, interpret_kluc: vyberovka ? null : interpret(autor), rok, zaner, kvalita, skladieb: skladby.length, trvanie_s: skladby.reduce((n, s) => n + s.s, 0), obal, oblubeny: false }
    ALBUMY.push({ a, x, disky: skladby.some((s) => s.disk === 2) })
    for (const s of skladby) SKLADBY.push({ kluc: `s${SKLADBY.length}`, nazov: s.nazov, interpret: s.autor ?? autor, interpret_kluc: interpret(s.autor ?? autor), album: nazov, album_kluc: a.kluc, disk: s.disk ?? null, cislo: s.cislo, trvanie_s: s.s, kvalita, obal, oblubena: false })
  }
  if (NAVRH) for (const x of U.albumy) album({ ...x, x, skladby: x.skladby.map(([nazov, cas], i) => { const [m, s] = cas.split(':'); return { nazov, s: +m * 60 + +s, cislo: i + 1 } }) })
  else for (let i = 0; i < 1600; i++) {
    const r = (k) => nahoda(i * 11 + k + 70000), vyberovka = i % 50 === 7, meno = (n) => `${A[n % A.length]} ${B[(n * 7) % B.length]}${n > 270 ? ' a priatelia' : ''}`, dva = i % 40 === 3, n = dva ? 24 : 6 + Math.floor(r(1) * 14)
    album({ nazov: `${NAZVY[Math.floor(r(2) * NAZVY.length)]}${r(3) < 0.4 ? ` ${1 + Math.floor(r(4) * 9)}` : ''}`, autor: vyberovka ? 'Rôzni interpreti' : meno(Math.floor(r(5) * 300)), vyberovka, rok: r(6) < 0.05 ? null : 1962 + Math.floor(r(7) * 65), zaner: r(8) < 0.06 ? null : ZANRE[Math.floor(r(9) * 8)], kvalita: KVALITA[Math.floor(r(10) * 6)], obal: r(11) > 0.1, skladby: Array.from({ length: n }, (_, s) => ({ nazov: `${NAZVY[(i * 5 + s * 3) % 16]}${s > 15 ? ' (naživo)' : ''}`, autor: vyberovka ? meno((i * 13 + s * 17) % 300) : undefined, s: 95 + Math.floor(nahoda(i * 100 + s) * 320), disk: dva ? 1 + Math.floor(s / 12) : null, cislo: dva ? (s % 12) + 1 : s + 1 })) })
  }
  const PODLA_A = new Map(ALBUMY.map((z) => [z.a.kluc, z])), PODLA_S = new Map(SKLADBY.map((s) => [s.kluc, s])), JEHO = Map.groupBy(SKLADBY, (s) => s.album_kluc)
  const chyba = (t) => { throw new Error(t) }
  const albumK = (k) => PODLA_A.get(k) ?? chyba('album v knižnici už nie je'), skladbaK = (k) => PODLA_S.get(k) ?? chyba('skladba v knižnici už nie je')
  const pridane = new Map(SKLADBY.map((s, i) => [s, i]))

  /* interpreti: zoznam tvoria interpreti albumov, podrobnosti má aj ten, kto je len na výberovke */
  const ALB_I = Map.groupBy(ALBUMY.filter((z) => z.a.interpret_kluc), (z) => z.a.interpret_kluc), SKL_I = Map.groupBy(SKLADBY, (s) => s.interpret_kluc)
  const sucet = (z) => z.reduce((n, s) => n + (s.trvanie_s ?? 0), 0)
  const clovek = (i) => { const z = ALB_I.get(i.kluc) ?? [], s = SKL_I.get(i.kluc) ?? []; return { ...i, albumov: z.length, skladieb: s.length, trvanie_s: sucet(s), obaly: z.filter((x) => x.a.obal).slice(0, 2).map((x) => x.a.kluc) } }
  /* slovenská abeceda ako v programe: Č za C, Ch za H, „2“ pred „10“ */
  const abeceda = new Intl.Collator('sk', { numeric: true }), podlaMena = (f) => (a, b) => abeceda.compare(f(a), f(b))
  const LUDIA = [...INTERPRETI.values()].filter((i) => ALB_I.has(i.kluc)).map(clovek).sort(podlaMena((x) => x.nazov))

  /* priečinky a čítanie */
  let PRIECINKY = process.argv.includes('bezhudby') ? [] : [{ id: 'p1', nazov: 'Hudba', cesta: 'D:\\Hudba', stav: 'hotovy' }], cita = null
  const nacitanych = () => (!PRIECINKY.length ? 0 : cita && PRIECINKY.length === 1 ? Math.floor(SKLADBY.length * cita.podiel) : SKLADBY.length)
  const skladby = () => SKLADBY.slice(0, nacitanych()), albumy = () => { const n = nacitanych(); return n === SKLADBY.length ? ALBUMY : ALBUMY.slice(0, Math.floor((ALBUMY.length * n) / SKLADBY.length)) }
  function precitaj(p) { p.stav = 'cita'; const od = Date.now(); cita = { podiel: 0 }; const c = setInterval(() => { cita.podiel = Math.min(1, (Date.now() - od) / 6000); if (cita.podiel === 1) { clearInterval(c); cita = null; p.stav = 'hotovy' } zmena() }, 500) }
  const nacitava = () => !!cita
  const pocty = (v) => [...v.reduce((m, k) => m.set(k, (m.get(k) ?? 0) + 1), new Map())].map(([nazov, albumov]) => ({ nazov, albumov })).sort((a, b) => b.albumov - a.albumov)
  const kniznica = () => { const s = skladby(), a = albumy(); return { stav: !PRIECINKY.length ? 'bez' : cita ? 'cita' : 'hotova', nacitava: nacitava(), skladieb: s.length, albumov: a.length, interpretov: PRIECINKY.length ? LUDIA.length : 0, trvanie_s: sucet(s), priebeh: cita && { hotovo: Math.floor(SKLADBY.length * cita.podiel), celkom: cita.podiel < 0.1 ? null : SKLADBY.length }, preskocenych: NAVRH ? 0 : 3, priecinky: PRIECINKY.map((p, i) => ({ ...p, skladieb: i ? 0 : s.length, albumov: i ? 0 : a.length })), zanre: pocty(a.map((z) => z.a.zaner).filter(Boolean)) } }

  /* obľúbené, naposledy hrané, zoznamy */
  const zNavrhu = (id) => { const [a, i] = id.split(/-(\d+)$/), n = ALBUMY.findIndex((z) => z.x?.id === a); return n < 0 ? SKLADBY[+i * 31 + a.length].kluc : JEHO.get(`a${n}`)[+i].kluc }
  let NAPOSLEDY = ['a9-2', 'polnoc-0', 'polnoc-1', 'ladove-3', 'a0-1', 'kvety-4', 'a4-0'].map(zNavrhu)
  const OBL = { s: ['polnoc-2', 'neon-0', 'a0-3', 'a4-1', 'zrno-4'].map(zNavrhu), a: ['a0', 'a11'], r: ['r0', 'r6', 'r10'] }
  let ZOZNAMY = [['Do auta', ['neon-0', 'neon-3', 'a5-1', 'a5-4', 'a1-0', 'a11-2']], ['K opravovaniu písomiek', ['ladove-0', 'a8-2', 'a6-1', 'vysina-3']], ['Nedeľné ráno', ['zrno-0', 'a2-2', 'polnoc-4', 'a9-0', 'dazdnik-1']]].map(([nazov, z], i) => ({ kluc: `z${i + 1}`, nazov, z: z.map(zNavrhu) })), dalsi = 4
  const S = (s) => ({ ...s, oblubena: OBL.s.includes(s.kluc) }), AL = (z) => ({ ...z.a, oblubeny: OBL.a.includes(z.a.kluc) })
  const zoznamK = (k) => ZOZNAMY.find((z) => z.kluc === k) ?? chyba('zoznam už nie je')
  const obaly = (z, n) => [...new Set(z.filter((s) => s.obal).map((s) => s.album_kluc))].slice(0, n)
  const zoznam = ({ kluc, nazov, z }) => { const s = z.map(skladbaK); return { kluc, nazov, skladieb: s.length, trvanie_s: sucet(s), obaly: obaly(s, 4) } }

  /* výber skladieb a radenie; v hľadaní musí byť v názve aspoň jedno slovo, ostatné môžu byť aj v interpretovi a albume */
  const sedi = (h, nazov, navyse) => { const w = cisty(h).split(/\s+/).filter(Boolean), n = cisty(nazov), o = `${n} ${cisty(navyse)}`; return w.length > 0 && w.every((x) => o.includes(x)) && w.some((x) => n.includes(x)) }
  const najdiS = (h) => skladby().filter((s) => sedi(h, s.nazov, `${s.interpret} ${s.album}`))
  const RADENIE = { nazov: podlaMena((s) => s.nazov), interpret: podlaMena((s) => s.interpret), album: podlaMena((s) => s.album), dlzka: (a, b) => (a.trvanie_s ?? 1e9) - (b.trvanie_s ?? 1e9), pridane: (a, b) => pridane.get(b) - pridane.get(a) }
  function vyber({ druh, kluc, kluce, hladat, zanre, radenie = '' }) {
    const z = { skladby: () => (hladat?.trim() ? najdiS(hladat) : skladby()), album: () => JEHO.get(albumK(kluc).a.kluc), interpret: () => { const v = (ALB_I.get(kluc) ?? []).flatMap((x) => JEHO.get(x.a.kluc)); return [...v, ...(SKL_I.get(kluc) ?? []).filter((s) => !v.includes(s))] }, zoznam: () => zoznamK(kluc).z.map(skladbaK), oblubene: () => OBL.s.map(skladbaK), naposledy: () => NAPOSLEDY.map(skladbaK), rad: () => [...new Set(R.z.map((x) => x.s))], kluce: () => kluce.slice(0, 500).map(skladbaK), nahodny_album: () => { const v = albumy().filter((x) => !zanre?.length || zanre.includes(x.a.zaner)); return JEHO.get(v[Math.floor(Math.random() * v.length)].a.kluc) } }[druh]?.() ?? chyba('neznámy výber skladieb')
    const f = RADENIE[radenie.replace('-', '')]
    return f ? [...z].sort(radenie.endsWith('-') ? (a, b) => f(b, a) : f) : z
  }
  const pismena = (z, f) => z.reduce((v, x, i) => { const t = f(x), p = /^ch/i.test(t) ? 'Ch' : /^[čřšž]/i.test(t) ? t[0].toUpperCase() : /^[a-z]/.test(cisty(t)) ? cisty(t)[0].toUpperCase() : '#'; if (!v.some((y) => y[0] === p)) v.push([p, i]); return v }, [])
  const strana = (z, { od = 0, pocet = 100 }, tvar, f) => ({ nacitava: nacitava(), celkom: z.length, polozky: z.slice(od, od + Math.min(pocet, 200)).map(tvar), ...(f && !od ? { pismena: pismena(z, f) } : {}) })
  const vyberAlbumy = ({ radenie = 'pridane', zanre = [], hladat }) => { const z = albumy().filter((x) => (!zanre.length || zanre.includes(x.a.zaner)) && (!hladat || sedi(hladat, x.a.nazov, x.a.interpret))), r = radenie.replace('-', ''); if (r === 'rok') z.sort((a, b) => (b.a.rok ?? 0) - (a.a.rok ?? 0)); else if (r === 'nazov' || r === 'interpret') z.sort(podlaMena((x) => x.a[r])); else if (!NAVRH) z.reverse(); return radenie.endsWith('-') ? z.reverse() : z }
  const ludia = ({ hladat }) => (!PRIECINKY.length ? [] : hladat ? LUDIA.filter((x) => sedi(hladat, x.nazov, '')) : LUDIA)

  /* rad skladieb */
  const R = { z: [], i: 0, nahodne: false, opakovat: 'nie', k: 0 }
  let hraRadio = null
  const dolozky = (z) => z.map((s) => ({ k: ++R.k, s, chyba: false }))
  function zamiesaj() { const z = R.z.splice(R.i + 1); for (let i = z.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [z[i], z[j]] = [z[j], z[i]] } R.z.push(...z) }
  const zla = (s) => !NAVRH && +s.kluc.slice(1) % 97 === 50
  function hraj(i, smer = 1) {
    while (R.z[i] && zla(R.z[i].s)) { R.z[i].chyba = true; i += smer }
    if (!R.z[i]) return false
    R.i = i; hraRadio = null
    const { s } = R.z[i]
    NAPOSLEDY = [s.kluc, ...NAPOSLEDY.filter((x) => x !== s.kluc)].slice(0, 40)
    pusti({ druh: 'skladba', kluc: s.kluc }); zmena()
    return true
  }
  function dalsia() { if (R.i + 1 < R.z.length && hraj(R.i + 1)) return true; return R.opakovat === 'vsetko' && R.z.length > 0 && hraj(0) }
  const polozka = (x) => ({ ...S(x.s), k: x.k, chyba: x.chyba })
  const rad = ({ od, pocet = 100 }) => { const o = od ?? Math.max(0, R.i - 1); return { celkom: R.z.length, teraz: R.z.length ? R.i : null, k: R.z[R.i]?.k ?? null, zostava_s: sucet(R.z.slice(R.i).map((x) => x.s)), nahodne: R.nahodne, opakovat: R.opakovat, od: o, polozky: R.z.slice(o, o + Math.min(pocet, 200)).map(polozka) } }
  const miesto = (k) => { const i = R.z.findIndex((x) => x.k === k); return i < 0 ? chyba('v rade už nie je') : i }
  const UPRAV = {
    pusti: ({ k }) => { hraj(miesto(k)) },
    presun: ({ k, na }) => { const hra = R.z[R.i]?.k, od = miesto(k); R.z.splice(Math.max(0, Math.min(R.z.length - 1, na)), 0, ...R.z.splice(od, 1)); R.i = Math.max(0, R.z.findIndex((x) => x.k === hra)) },
    odober: ({ k }) => { const i = miesto(k); if (i === R.i) chyba('Skladba, ktorá hrá, sa z radu odobrať nedá.'); R.z.splice(i, 1); if (i < R.i) R.i-- },
    vyprazdni: () => { R.z = R.z.slice(R.i, R.i + 1); R.i = 0 },
    nahodne: ({ ano }) => { if (R.nahodne === ano) return; R.nahodne = ano; if (ano) return zamiesaj(); const hra = R.z[R.i]?.k; R.z.sort((a, b) => a.k - b.k); R.i = Math.max(0, R.z.findIndex((x) => x.k === hra)) },
    opakovat: ({ ako }) => { R.opakovat = ako },
  }

  /* rádiá */
  const FARBY = ['#2f5596', '#34793a', '#9c5a24', '#7a3f8f', '#8a2f46', '#256f79', '#5a6472', '#3d4f8f']
  let RADIA = U.radia.map((r) => ({ kluc: r.id, nazov: r.nazov, krajina: r.krajina, temy: r.temy, hra: null, farba: r.farba, logo: null, kvalita: r.kvalita, verejnopravne: r.znaky.includes('verejnopráv'), bez_reklam: r.znaky.includes('bez reklám'), posluchaci: r.znaky.includes('poslucháč'), vlastne: false, stav: 'dobre', chyba: null, znie: r.hra })), dalsieR = 1
  const RA = ({ znie, ...r }) => ({ ...r, hra: hraRadio === r.kluc ? znie || null : null, oblubene: OBL.r.includes(r.kluc) }), radioK = (k) => RADIA.find((r) => r.kluc === k) ?? chyba('rádio už nie je')
  const over = (r, adresa) => { Object.assign(r, { stav: 'overuje', chyba: null }); setTimeout(() => { Object.assign(r, adresa.includes('zle') ? { stav: 'chyba', chyba: 'Na adrese sa nič neozvalo. Skontroluj ju alebo to skús neskôr.' } : { stav: 'dobre', kvalita: 'MP3 192' }); zmena() }, 1800) }
  const RADIO = { odober: (r) => { RADIA = RADIA.filter((x) => x !== r) }, premenuj: (r, { nazov }) => { r.nazov = nazov.trim() || chyba('Zadaj názov rádia.') }, over: (r) => over(r, 'https://radio.skuska') }

  const ZVUK = { vyrovnat: true, ladenie: false, vizualizer: false }
  let viz
  const kresby = new Set()
  const obal = (k) => { const z = albumK(k[0] === 's' ? skladbaK(k).album_kluc : k); return !z.a.obal ? null : z.x ? 'data:image/svg+xml,' + encodeURIComponent(kresli(z.x.scena, z.x.paleta, 3).replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ')) : svg(z.a.kluc, 320, 320) }
  const ZOZNAM = {
    novy: ({ nazov, co }) => { let n = nazov?.trim() || chyba('Zadaj názov zoznamu.'), i = 2; while (ZOZNAMY.some((z) => z.nazov === n)) n = `${nazov.trim()} ${i++}`; const z = [...new Set(co ? vyber(co).map((s) => s.kluc) : [])]; ZOZNAMY.push({ kluc: `z${dalsi}`, nazov: n, z }); return { kluc: `z${dalsi++}`, nazov: n, pridanych: z.length } },
    premenuj: ({ kluc, nazov }) => { const n = nazov?.trim() || chyba('Zadaj názov zoznamu.'); if (ZOZNAMY.some((z) => z.nazov === n && z.kluc !== kluc)) chyba(`Zoznam ${n} už máš.`); zoznamK(kluc).nazov = n; return { kluc, nazov: n, pridanych: 0 } },
    zmaz: ({ kluc }) => { ZOZNAMY = ZOZNAMY.filter((z) => z !== zoznamK(kluc)); return null },
    pridaj: ({ kluc, co }) => { const z = zoznamK(kluc), nove = [...new Set(vyber(co).map((s) => s.kluc))].filter((k) => !z.z.includes(k)); z.z.push(...nove); return { kluc, nazov: z.nazov, pridanych: nove.length } },
    odober: ({ kluc, skladba }) => { const z = zoznamK(kluc); z.z = z.z.filter((k) => k !== skladba); return null },
    presun: ({ kluc, skladba, na }) => { const { z } = zoznamK(kluc); z.splice(z.indexOf(skladba), 1); z.splice(na, 0, skladba); return null },
  }
  const po = (v) => { zmena(); return v ?? null }
  const prikazy = {
    ly_kniznica: kniznica,
    ly_priecinok: ({ urob, id }) => { if (urob === 'vyber') { const p = { id: `p${PRIECINKY.length + 1}`, nazov: PRIECINKY.length ? 'Zálohy › CD' : 'Hudba', cesta: PRIECINKY.length ? 'E:\\Zálohy\\CD' : 'D:\\Hudba', stav: 'cita' }; PRIECINKY.push(p); precitaj(p) } else if (urob === 'odober') PRIECINKY = PRIECINKY.filter((p) => p.id !== id); else if (urob === 'precitaj') precitaj(PRIECINKY[0]); return po() },
    ly_albumy: (v) => strana(vyberAlbumy(v), v, AL, { nazov: (x) => x.a.nazov, interpret: (x) => x.a.interpret }[v.radenie]),
    ly_album: ({ kluc }) => { const z = albumK(kluc); return { ...AL(z), skladby: JEHO.get(kluc).slice(0, 200).map(S), disky: z.disky, dalsie: z.a.interpret_kluc ? ALB_I.get(z.a.interpret_kluc).filter((x) => x !== z).sort((a, b) => (b.a.rok ?? 0) - (a.a.rok ?? 0)).slice(0, 60).map(AL) : [] } },
    ly_interpreti: (v) => strana(ludia(v), v, (x) => x, (x) => x.nazov),
    ly_interpret: ({ kluc }) => ({ ...clovek([...INTERPRETI.values()].find((x) => x.kluc === kluc) ?? chyba('interpret v knižnici už nie je')), albumy: (ALB_I.get(kluc) ?? []).toSorted((a, b) => (b.a.rok ?? 0) - (a.a.rok ?? 0)).map(AL) }),
    ly_skladby: ({ co, ...v }) => { const z = vyber(co), r = co.radenie?.replace('-', ''); return { ...strana(z, v, S, ['nazov', 'interpret', 'album'].includes(r) ? (s) => s[r] : null), trvanie_s: sucet(z) } },
    ly_obaly: ({ kluce }) => { const o = {}, nove = kluce.filter((k) => !kresby.has(k)); for (const k of kluce) if (kresby.has(k)) { const b = obal(k); if (b) o[k] = b } if (nove.length) setTimeout(() => { for (const k of nove) kresby.add(k); zmena() }, 250); return o },
    ly_hladaj: ({ hladat, pocet = 24 }) => { const v = { pocet }, s = najdiS(hladat); return { nacitava: nacitava(), interpreti: strana(ludia({ hladat }), v, (x) => x), albumy: strana(vyberAlbumy({ hladat }), v, AL), skladby: { ...strana(s, v, S), trvanie_s: sucet(s) }, radia: strana(RADIA.filter((r) => sedi(hladat, `${r.nazov} ${r.temy.join(' ')}`, '')), v, RA) } },
    ly_prehrat: ({ co, od, kluc, nahodne }) => { const z = vyber(co); if (!z.length) chyba('Nie je čo prehrať.'); if (nahodne !== undefined) R.nahodne = nahodne; let i = kluc && z[od ?? 0]?.kluc !== kluc ? Math.max(0, z.findIndex((s) => s.kluc === kluc)) : (od ?? (R.nahodne ? Math.floor(Math.random() * z.length) : 0)); R.z = dolozky(z); if (R.nahodne) { R.z.unshift(...R.z.splice(i, 1)); R.i = i = 0; zamiesaj() } if (!hraj(i)) chyba('Žiadna z týchto skladieb sa nedá prehrať.'); return null },
    ly_zarad: ({ co, kam }) => { const z = vyber(co); if (!R.z.length) { prikazy.ly_prehrat({ co }); return { pridanych: z.length } } R.z.splice(kam === 'dalsie' ? R.i + 1 : R.z.length, 0, ...dolozky(z)); return po({ pridanych: z.length }) },
    ly_rad: rad,
    ly_rad_uprav: ({ urob, ...v }) => { (UPRAV[urob] ?? chyba('neznámy úkon'))(v); return po() },
    ly_hra: () => ({ skladba: R.z.length && !hraRadio ? polozka(R.z[R.i]) : null, radio: hraRadio ? RA(radioK(hraRadio)) : null, poradie: R.z.length ? R.i + 1 : null, celkom: R.z.length, nahodne: R.nahodne, opakovat: R.opakovat, ton_a: ZVUK.ladenie ? 432.1 : 440.3 }),
    ly_oblub: ({ kluc, ano }) => { const z = OBL[kluc[0]]; if (ano && !z.includes(kluc)) z.unshift(kluc); else if (!ano) OBL[kluc[0]] = z.filter((k) => k !== kluc); return po() },
    ly_oblubene: () => ({ radia: OBL.r.map(radioK).map(RA), albumy: OBL.a.map(albumK).map(AL), skladieb: OBL.s.length }),
    ly_naposledy_vymaz: () => { NAPOSLEDY = []; return po() },
    ly_zoznamy: () => ZOZNAMY.map(zoznam),
    ly_zoznam_uprav: ({ urob, ...v }) => po((ZOZNAM[urob] ?? chyba('neznámy úkon'))(v)),
    ly_radia: () => ({ radia: [...RADIA].sort((a, b) => b.vlastne - a.vlastne).map(RA), temy: [...new Set(RADIA.flatMap((r) => r.temy))].sort((a, b) => a.localeCompare(b, 'sk')) }),
    ly_radio_pridaj: ({ nazov, adresa, krajina = 'Slovensko' }) => { if (!nazov?.trim()) chyba('Zadaj názov rádia.'); if (!/^https?:\/\/\S+\.\S+/.test(adresa.trim())) chyba('Adresa má začínať https:// alebo http://'); const r = { kluc: `r.${dalsieR++}`, nazov: nazov.trim(), krajina, temy: ['Moje'], hra: null, farba: FARBY[dalsieR % 8], logo: null, kvalita: '', verejnopravne: false, bez_reklam: false, posluchaci: false, vlastne: true }; RADIA.push(r); over(r, adresa); return po({ kluc: r.kluc }) },
    ly_radio_uprav: ({ urob, kluc, ...v }) => { const r = radioK(kluc); if (!r.vlastne) chyba('Upraviť sa dá len vlastné rádio.'); (RADIO[urob] ?? chyba('neznámy úkon'))(r, v); return po() },
    ly_zvuk: (v) => { const z = Object.entries(v).filter(([k]) => k in ZVUK); for (const [k, h] of z) ZVUK[k] = h; if (z.length) zmena(); return { ...ZVUK } },
    ly_vizualizer: ({ ano }) => { clearInterval(viz); if (ano) { let n = 0; viz = setInterval(() => { n++; udalost({ vizualizer: Array.from({ length: 48 }, (_, i) => Math.round(255 * Math.max(0, (1 - i / 64) * (0.45 + 0.4 * Math.sin(n / 5 + i * 0.7) * Math.sin(n / 17 + i)))))}) }, 33) } return null },
  }
  return {
    prikazy,
    /* pre skúšobný prehrávač */
    dielo: (co) => {
      if (co.druh === 'radio') { hraRadio = co.kluc; const r = radioK(co.kluc), i = RADIA.indexOf(r), n = RADIA.length; return { nazov: r.nazov, podnazov: r.znie || null, zivo: true, predosly: { nazov: RADIA[(i + n - 1) % n].nazov }, dalsi: { nazov: RADIA[(i + 1) % n].nazov } } }
      const s = skladbaK(co.kluc); hraRadio = null
      return { nazov: s.nazov, podnazov: `${s.interpret} · ${s.album}`, trvanie_ms: s.trvanie_s * 1000, predosly: { nazov: R.z[R.i - 1]?.s.nazov ?? s.nazov }, dalsi: R.z[R.i + 1] || R.opakovat === 'vsetko' ? { nazov: (R.z[R.i + 1] ?? R.z[0]).s.nazov } : null }
    },
    krok: (o) => {
      if (hraRadio) { const n = RADIA.length, i = RADIA.findIndex((r) => r.kluc === hraRadio); return pusti({ druh: 'radio', kluc: RADIA[(i + o + n) % n].kluc }) }
      if (o > 0) return dalsia() || chyba('Ďalšia skladba nie je.')
      if (poloha() > 4000 || !hraj(R.i - 1, -1)) hraj(R.i)
    },
    /** Skladba dohrala; `true` = hrá sa ďalej. */
    koniec: () => (R.opakovat === 'jednu' ? hraj(R.i) : dalsia()),
  }
}
