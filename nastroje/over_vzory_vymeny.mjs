// Nezávislý rozhodca vzorov šifrovania výmeny: všetko prepočíta cez Web Crypto (to isté rozhranie má prehliadač,
// Node aj Cloudflare Workers), bez jediného riadka z balíka orchidea-vymena.
//   node nastroje/over_vzory_vymeny.mjs [cesta k sifrovanie.json]
import { readFileSync } from 'node:fs';

const cesta = process.argv[2] ?? new URL('../vymena/tests/vzory/sifrovanie.json', import.meta.url);
const v = JSON.parse(readFileSync(cesta, 'utf8'));
const { subtle } = globalThis.crypto;
const bajtyTextu = (t) => new TextEncoder().encode(t);
const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');
const zHex = (t) => Uint8Array.from(t.match(/../g) ?? [], (x) => parseInt(x, 16));
const url = (b) => btoa(Array.from(b, (x) => String.fromCharCode(x)).join('')).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const sha = async (b) => new Uint8Array(await subtle.digest('SHA-256', b));

let kontrol = 0;
const chyby = [];
function over(podmienka, co) {
  kontrol++;
  if (!podmienka) chyby.push(co);
}

/** Prísne base64url: len znaky abecedy a jediný možný zápis. */
function zUrl(t) {
  if (!/^[A-Za-z0-9_-]*$/.test(t) || t.length % 4 === 1) return null;
  const b = Uint8Array.from(atob(t.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
  return url(b) === t ? b : null;
}

async function kluce(tajomstvo) {
  const ikm = await subtle.importKey('raw', tajomstvo, 'HKDF', false, ['deriveBits']);
  const odvod = async (info, n) =>
    new Uint8Array(await subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt: bajtyTextu('vymena v1'), info: bajtyTextu(info) }, ikm, n * 8));
  const [sifra, domacnost, pristup] = [await odvod('sifra', 32), await odvod('domacnost', 16), await odvod('pristup', 32)];
  return { sifra, domacnost, pristup, aes: await subtle.importKey('raw', sifra, 'AES-GCM', false, ['encrypt', 'decrypt']) };
}

const ABECEDA = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
const bity = (b) => [...b].map((x) => x.toString(2).padStart(8, '0')).join('');
async function kodZTajomstva(t) {
  const b = bity(t) + '00' + bity(await sha(t)).slice(0, 10);
  return b.match(/.{5}/g).map((x) => ABECEDA[parseInt(x, 2)]).join('').match(/.{4}/g).join('-');
}
async function tajomstvoZKodu(k) {
  const z = k.toUpperCase().replace(/[\s-]/g, '').replace(/O/g, '0').replace(/[IL]/g, '1');
  if (z.length !== 28 || [...z].some((c) => !ABECEDA.includes(c))) return null;
  const b = [...z].map((c) => ABECEDA.indexOf(c).toString(2).padStart(5, '0')).join('');
  const t = Uint8Array.from(b.slice(0, 128).match(/.{8}/g), (x) => parseInt(x, 2));
  return (await kodZTajomstva(t)).replace(/-/g, '') === z ? t : null;
}

function aad(domacnost, meno, poradie) {
  const a = new Uint8Array(43);
  a.set(bajtyTextu('OV1'));
  a.set(domacnost, 3);
  a.set(meno, 19);
  new DataView(a.buffer).setBigUint64(35, BigInt(poradie));
  return a;
}
const obsahVzoru = (o) => (typeof o === 'string' ? o : o.zaciatok + o.opakuj.repeat(o.pocet) + o.koniec);

async function zasifruj(k, meno, poradie, nonce, obsah) {
  const o = bajtyTextu(obsah);
  const d = new Uint8Array(Math.max(1, Math.ceil(o.length / 4096)) * 4096).fill(32);
  d.set(o);
  const s = new Uint8Array(await subtle.encrypt({ name: 'AES-GCM', iv: nonce, additionalData: aad(k.domacnost, meno, poradie) }, k.aes, d));
  const ob = new Uint8Array(15 + s.length);
  ob.set(bajtyTextu('OV1'));
  ob.set(nonce, 3);
  ob.set(s, 15);
  return ob;
}
/** Vráti { obsah } alebo { dovod }. */
async function otvor(k, meno, poradie, text) {
  const b = text.length <= 131072 ? zUrl(text) : null;
  const n = b ? b.length - 31 : 0;
  if (n <= 0 || n % 4096 || b[0] !== 0x4f || b[1] !== 0x56 || b[2] !== 0x31) return { dovod: 'tvar' };
  let d;
  try {
    d = await subtle.decrypt({ name: 'AES-GCM', iv: b.slice(3, 15), additionalData: aad(k.domacnost, meno, poradie) }, k.aes, b.slice(15));
  } catch {
    return { dovod: 'znacka' };
  }
  try {
    const obsah = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(d).replace(/ +$/, '');
    const j = JSON.parse(obsah);
    if (typeof j?.format !== 'string' || !j.format) throw 0;
    return { obsah, j };
  } catch {
    return { dovod: 'obsah' };
  }
}

for (const x of v.odvodenie) {
  const t = zHex(x.tajomstvo);
  const k = await kluce(t);
  over((await kodZTajomstva(t)) === x.kod, `kód ${x.kod}`);
  over(hex(k.sifra) === x.sifra, `sifra ${x.kod}`);
  over(hex(k.domacnost) === x.domacnost, `domacnost ${x.kod}`);
  over(hex(k.pristup) === x.pristup, `pristup ${x.kod}`);
  over(`Bearer ${url(k.pristup)}` === x.hlavicka, `hlavicka ${x.kod}`);
  over(hex(await sha(k.pristup)) === x.odtlacok_pristupu, `odtlacok ${x.kod}`);
}
for (const x of v.kod_prijat) over(hex((await tajomstvoZKodu(x.vstup)) ?? []) === x.tajomstvo, `kód prijať: ${x.popis}`);
for (const x of v.kod_odmietnut) over((await tajomstvoZKodu(x.vstup)) === null, `kód odmietnuť: ${x.popis}`);

for (const x of v.obaly_prijate) {
  const k = await kluce(zHex(x.tajomstvo));
  const meno = zUrl(x.meno);
  const obsah = obsahVzoru(x.obsah);
  const ob = await zasifruj(k, meno, x.poradie, zHex(x.nonce), obsah);
  over(bajtyTextu(obsah).length === x.obsah_bajtov, `${x.id}: dĺžka obsahu`);
  over(hex(aad(k.domacnost, meno, x.poradie)) === x.aad, `${x.id}: aad`);
  over(url(ob).length === x.obal_znakov && ob.length === x.obal_bajtov, `${x.id}: dĺžka obalu`);
  over(x.obal === null || x.obal === url(ob), `${x.id}: obal`);
  over(hex(await sha(ob)) === x.obal_sha256, `${x.id}: SHA-256`);
  over(hex(ob.slice(-16)) === x.znacka, `${x.id}: značka`);
  over((await otvor(k, meno, x.poradie, x.obal ?? url(ob))).obsah === obsah, `${x.id}: otvorenie`);
}
for (const x of v.obaly_odmietnute) {
  const r = await otvor(await kluce(zHex(x.tajomstvo)), zUrl(x.meno), x.poradie, x.obal);
  over(r.dovod === x.dovod, `${x.id}: čaká ${x.dovod}, vyšlo ${r.dovod ?? 'prijaté'}`);
}
{
  const k = await kluce(zHex(v.postupnost.tajomstvo));
  const meno = zUrl(v.postupnost.meno);
  let p = null;
  for (const x of v.postupnost.kroky) {
    let vysledok;
    if (p && x.poradie < p.poradie) vysledok = 'starsi';
    else if (p && x.poradie === p.poradie) vysledok = x.obal === p.obal ? 'rovnaky' : 'odmietnut';
    else {
      const { j, dovod } = await otvor(k, meno, x.poradie, x.obal);
      const sedi = !p || (p.j.format === j.format && ['program', 'zariadenie'].every((m) => p.j[m] === undefined || p.j[m] === j[m]));
      vysledok = dovod ?? (sedi ? 'novy' : 'odmietnut');
      if (vysledok === 'novy') p = { poradie: x.poradie, obal: x.obal, j };
    }
    over(vysledok === x.vysledok, `postupnosť „${x.popis}“: čaká ${x.vysledok}, vyšlo ${vysledok}`);
  }
}
const meno = (t) => t.length === 22 && zUrl(t) !== null;
const poradie = (t) => /^[1-9][0-9]{0,15}$/.test(t) && Number(t) <= Number.MAX_SAFE_INTEGER;
const pristup = (h) => {
  const t = /^Bearer ([A-Za-z0-9_-]{43})$/.exec(h)?.[1];
  return t && zUrl(t);
};
for (const x of v.odvodenie) over(pristup(x.hlavicka), `hlavička prijať ${x.kod}`);
for (const h of v.sluzba.hlavicka_odmietnut) over(!pristup(h), `hlavička odmietnuť ${JSON.stringify(h)}`);
for (const t of v.sluzba.meno_prijat) over(meno(t), `meno prijať ${t}`);
for (const t of v.sluzba.meno_odmietnut) over(!meno(t), `meno odmietnuť ${JSON.stringify(t)}`);
for (const t of v.sluzba.poradie_prijat) over(poradie(t), `poradie prijať ${t}`);
for (const t of v.sluzba.poradie_odmietnut) over(!poradie(t), `poradie odmietnuť ${JSON.stringify(t)}`);
for (const n of v.sluzba.obal_znakov_prijat) over(n <= v.sluzba.obal_najviac_znakov, `veľkosť prijať ${n}`);
for (const n of v.sluzba.obal_znakov_odmietnut) over(n > v.sluzba.obal_najviac_znakov, `veľkosť odmietnuť ${n}`);

{
  // najjednoduchšia služba: domácnosť podľa odtlačku prístupu, pri každom mene len posledný obal
  const uloz = new Map();
  for (const x of v.zapisy) {
    const kluc = `${hex(await sha(pristup(x.hlavicka)))} ${x.meno}`;
    const mam = uloz.get(kluc);
    const prijat = !mam || x.poradie > mam.poradie || (x.poradie === mam.poradie && x.obal === mam.obal);
    if (prijat) uloz.set(kluc, { poradie: x.poradie, obal: x.obal });
    over(prijat === (x.vysledok === 'prijat'), `zápis „${x.popis}“`);
    over(uloz.get(kluc).poradie === x.ulozene_poradie, `uložené poradie „${x.popis}“`);
    over(x.obal.length <= v.sluzba.obal_najviac_znakov && zUrl(x.obal) !== null, `tvar obalu „${x.popis}“`);
  }
}

for (const c of chyby) console.error('CHYBA', c);
console.log(`${kontrol - chyby.length} z ${kontrol} kontrol v poriadku`);
process.exit(chyby.length ? 1 : 0);
