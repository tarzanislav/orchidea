// SPDX-License-Identifier: Apache-2.0
import type { Druh, Program, Relacia, Stanica } from '../../../03-data/schema/program.ts';
import { najdiDruh, najdiZanre } from '../hladanie/slovnik.ts';
import { hladkaj } from '../hladanie/text.ts';
import { kodKrajiny, najdiKrajiny } from '../program/krajiny.ts';
import { zaradStanicu, zoradStanice } from '../program/stanice.ts';
import { doplnZTextu } from '../program/temy.ts';

/**
 * Program z verejných stránok samotných staníc. Stránku stiahne zariadenie
 * diváka, raz za deň, a program ostáva v ňom. Berie sa stanica, čas, názov,
 * príznaky, krátky opis a odkaz na stránku relácie, obrázky nie.
 *
 * Každý čitateľ pozná iba svoju stránku. Keď ju stanica prerobí, vráti
 * prázdny zoznam a ostatné fungujú ďalej.
 */
export interface ZdrojStranok {
  id: string;
  nazov: string;
  /** Koľko dní dopredu stránka ukazuje. */
  dniVpred: number;
  /** Včerajšok na stránke už nie je. */
  bezVcerajska?: boolean;
  /** Stanica necháva na stránke aj starý program, mesiac aj viac. */
  archiv?: boolean;
  /** Všetky dni sú na jednej stránke, stačí ju stiahnuť raz. */
  naraz?: boolean;
  /** Stránky s rovnakou skupinou majú spoločný server, preto sa ich pýtame po jednej. */
  skupina?: string;
  citaj(html: string, den: string): Polozka[];
}

/** Riadok programu. Keď stránka koniec neuvádza, zistí sa z ďalšieho riadka. */
export interface Polozka {
  stanica: string;
  od: number;
  do?: number;
  nazov: string;
  podnazov?: string;
  opis?: string;
  ludia?: string[];
  cast?: number;
  /** v minútach */
  dlzka?: number;
  /** Hudobná slučka: trvá do ďalšieho riadka, aj keby to bol celý deň. */
  slucka?: boolean;
  seria?: number;
  povodny?: string;
  odkaz?: string;
  /** druh, ktorý vyplýva zo stanice alebo z jej označenia */
  druh?: Druh;
  /** rok a krajiny výroby, ak ich stránka uvádza zvlášť */
  rok?: number;
  krajiny?: string[];
  /** žáner a druh slovami stanice; prázdny zoznam znamená, že sa nemajú hádať z opisu a dĺžky */
  kategorie?: string[];
  premiera?: boolean;
  nazivo?: boolean;
  titulky?: boolean;
  audiokomentar?: boolean;
}

const MINUTA = 60_000;
const HODINA = 60 * MINUTA;
const DEN = 24 * HODINA;
/** Praha a Bratislava majú vždy rovnaký čas. */
const PASMO = 'Europe/Bratislava';

// ---------------------------------------------------------------- texty a časy

const ENTITY: Record<string, string> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', shy: '', ndash: '–', mdash: '—', hellip: '…',
  bdquo: '„', ldquo: '“', rdquo: '”', sbquo: '‚', lsquo: '‘', rsquo: '’', laquo: '«', raquo: '»', times: '×', deg: '°',
};

/** Obyčajný text z kúska stránky: bez značiek, entít a zbytočných medzier. */
export function textZoStranky(html: string): string {
  return html.replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]*>/g, ' ')
    .replace(/&(?:#x([0-9a-f]{1,6})|#(\d{1,7})|([a-z]{2,8}));/gi, (cele, sest?: string, des?: string, meno?: string) => {
      if (meno) return ENTITY[meno] ?? cele;
      const k = sest ? parseInt(sest, 16) : Number(des);
      return k > 31 && k <= 0x10ffff && !(k >= 0xd800 && k < 0xe000) ? String.fromCodePoint(k) : ' ';
    })
    .replace(/\s+/g, ' ').replace(/ ([.,;!?…)]|:(?= |$))/g, '$1').trim();
}

let hodinyPasma: Intl.DateTimeFormat | undefined;
/** O koľko je u nás viac než UTC. */
function posunPasma(t: number): number {
  hodinyPasma ??= new Intl.DateTimeFormat('en-US', { timeZone: PASMO, hour12: false, year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' });
  const c: Record<string, number> = {};
  for (const { type, value } of hodinyPasma.formatToParts(new Date(t))) c[type] = Number(value);
  return Date.UTC(c.year, c.month - 1, c.day, c.hour % 24, c.minute) - Math.floor(t / MINUTA) * MINUTA;
}

/** Náš miestny čas dňa RRRR-MM-DD v milisekundách UTC, nech je zariadenie kdekoľvek. */
export function casUNas(den: string, minuty: number): number {
  const miestne = Date.parse(`${den}T00:00:00Z`) + minuty * MINUTA;
  return miestne - posunPasma(miestne - posunPasma(miestne));
}

/**
 * Časy na stránke idú za sebou bez dátumu. Veľký pokles znamená, že prešla polnoc;
 * neskorý večer na začiatku stránky je dobeh predošlého dňa.
 */
function dniStanice(den: string, zacinaVecerom: boolean): (hodiny: number, minuty: number) => number {
  let posun = 0, posledny = -1;
  return (hodiny, minuty) => {
    const m = hodiny * 60 + minuty;
    if (posledny < 0 && zacinaVecerom && hodiny >= 18) posun = -1;
    else if (posledny >= 0 && m < posledny - 6 * 60) posun++;
    posledny = m;
    return casUNas(den, m + posun * 1440);
  };
}

/** Rozdelí text na časti, ktoré sa začínajú vzorom. Čo je pred prvým, zahodí. */
function rozdel(text: string, vzor: RegExp): [RegExpMatchArray, string][] {
  const m = [...text.matchAll(vzor)];
  return m.map((x, i) => [x, text.slice(x.index! + x[0].length, m[i + 1]?.index ?? text.length)]);
}

/** Dlhšia značka na stránkach staníc nemá čo hľadať a vzory by na nej uviazli. */
const NAJDLHSIA_ZNACKA = 4_000;
/**
 * Poškodená alebo podvrhnutá stránka s neuzavretými značkami by vzory nižšie spomalila na minúty.
 * Preto sa najprv zahodia poznámky, neuzavreté začiatky značiek a nezmyselne dlhé značky; každý krok prejde text raz.
 */
export function bezNeuzavretych(html: string): string {
  let t = '', od = 0;
  for (let i = html.indexOf('<!--'); i >= 0; i = html.indexOf('<!--', od)) {
    t += html.slice(od, i);
    const koniec = html.indexOf('-->', i + 4);
    od = koniec < 0 ? i + 4 : koniec + 3;
    if (koniec < 0) break; // bez konca už žiadna ďalšia poznámka nie je
  }
  return (t + html.slice(od)).replace(/<(?=[^<>]*(?:<|$))/g, '').replace(/<[^<>]*>/g, (z) => (z.length > NAJDLHSIA_ZNACKA ? '' : z));
}

const prvy = (t: string, vzor: RegExp) => t.match(vzor)?.[1];
const cas = (t: string | undefined): [number, number] | null => {
  const m = t?.match(/(\d{1,2}):(\d{2})/);
  return m && Number(m[1]) < 25 && Number(m[2]) < 60 ? [Number(m[1]), Number(m[2])] : null;
};

// ---------------------------------------------------------------- Česká televízia

/** „: M. Hrubešová, B. Holišová a další. Scénář K. Šiktanc. Režie V. Janečková“ */
function ludiaCt(t: string): string[] {
  const herci = t.replace(/^[\s:]+/, '').split(/\s+a další|\.\s+(?=(?:Scénář|Námět|Hudba|Kamera|Střih|Režie|Připravili?|Účinkuj)\b)/)[0];
  const rezia = prvy(t, /Režie\s+(.+?)(?:\s*$|\.\s+(?=(?:Scénář|Námět|Hudba|Kamera|Střih|Připravili?)\b))/u);
  return [...new Set([...herci.split(/,\s+|\s+a\s+/), ...(rezia ? rezia.split(/,\s+|\s+a\s+/) : [])].map((x) => x.trim()).filter((x) => /^\p{Lu}[\p{L}.'’ -]{2,40}$/u.test(x)))].slice(0, 12);
}

const ct: ZdrojStranok = {
  id: 'ct', nazov: 'Česká televize', dniVpred: 9, archiv: true,
  citaj(html, den) {
    const v: Polozka[] = [];
    const casy = new Map<string, ReturnType<typeof dniStanice>>();
    for (const [nadpis, cast] of rozdel(html, /<h3\b[^>]*>([^<]*)<\/h3>/g)) {
      const stanica = prvy(textZoStranky(nadpis[1]), / na (ČT.+)$/);
      if (!stanica) continue;
      if (!casy.has(stanica)) casy.set(stanica, dniStanice(den, false));
      for (const [, li] of rozdel(cast, /<li class="programme\b[^>]*>/g)) {
        const zaciatok = cas(prvy(li, /class="(?:progTime|currentlyRunningTime)[^"]*"[^>]*>([^<]*)/));
        const nazov = textZoStranky(prvy(li, /class="progTitle"[^>]*>([\s\S]*?)<\/a>/) ?? '');
        if (!zaciatok || !nazov) continue;
        const p: Polozka = { stanica, od: casy.get(stanica)!(...zaciatok), nazov };
        const cesta = prvy(li, /href="([^"]*)" class="progTitle"/);
        if (cesta && /^\/porady\/[\w/-]+$/.test(cesta)) p.odkaz = `https://www.ceskatelevize.cz${cesta}`;
        const podnazov = textZoStranky(prvy(li, /<h5[^>]*>([\s\S]*?)<\/h5>/) ?? '');
        if (podnazov) p.podnazov = podnazov;
        const text = prvy(li, /<\/h[45]>\s*<p>([\s\S]*?)<\/p>/) ?? '';
        const ludia = ludiaCt(textZoStranky(prvy(text, /class="hraji"[^>]*>([\s\S]*?)<\/span>/) ?? ''));
        if (ludia.length) p.ludia = ludia;
        const opis = textZoStranky(text.replace(/<span class="(?:vice|hraji)"[^>]*>[\s\S]*?<\/span>/g, ''));
        if (opis) p.opis = opis;
        const cislo = prvy(li, /class="dil"[^>]*>\s*\((\d{1,5})/), dlzka = prvy(li, /class="stopaz"[^>]*>\s*(\d{1,3})/);
        if (cislo) p.cast = Number(cislo);
        if (dlzka) p.dlzka = Number(dlzka);
        const ma = (znak: string) => li.includes(`title="${znak}"`);
        if (ma('Premiéra')) p.premiera = true;
        if (ma('Živě')) p.nazivo = true;
        if (ma('Skryté titulky') || ma('V původním znění s titulky')) p.titulky = true;
        if (ma('Zvukový popis')) p.audiokomentar = true;
        const druh = druhStanice(stanica, nazov);
        if (druh) p.druh = druh;
        v.push(p);
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- Slovenská televízia a rozhlas

const STANICE_STVR: Record<string, string> = { jednotka: 'Jednotka', dvojka: 'Dvojka', 24: 'STVR 24', sport: 'STVR Šport' };

const stvr: ZdrojStranok = {
  id: 'stvr', nazov: 'STVR', dniVpred: 7, archiv: true,
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [sekcia, cast] of rozdel(html, /<section\b[^>]*\btvp-channel--([\w-]+)[^>]*>/g)) {
      const stanica = STANICE_STVR[sekcia[1]];
      if (!stanica) continue;
      const kedy = dniStanice(den, true);
      for (const [znacka, karta] of rozdel(cast, /<div\b[^>]*\bdata-js-tvfilter-item\b[^>]*>/g)) {
        const zaciatok = cas(prvy(karta, /tvp-card__time"[^>]*>([^<]*)/));
        const nazov = textZoStranky(prvy(karta, /\bdata-tvp-title\b[^>]*>([\s\S]*?)<\/(?:a|span|div|h3)>/) ?? '');
        if (!zaciatok || !nazov) continue;
        const p: Polozka = { stanica, od: kedy(...zaciatok), nazov };
        const cesta = prvy(karta, /href="(\/televizia\/archiv\/\d+\/\d+)"/);
        if (cesta) p.odkaz = `https://www.stvr.sk${cesta}`;
        const opis = textZoStranky(prvy(karta, /tvp-card__perex"[^>]*>([\s\S]*?)<\/p>/) ?? '');
        if (opis) p.opis = opis;
        if (/\bbcast_cc\b/.test(karta)) p.titulky = true;
        if (/\bbcast_adesc\b/.test(karta)) p.audiokomentar = true;
        const druh = druhStanice(stanica, nazov) ?? (/\brating-1\b/.test(znacka[0]) ? 'deti' : undefined);
        if (druh) p.druh = druh;
        v.push(p);
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- JOJ

const STANICE_JOJ: Record<string, string> = {
  1: 'JOJ', 2: 'JOJ Plus', 3: 'JOJ Krimi', 5: 'Jojko', 6: 'JOJ Cinema', 10: 'CS Film', 11: 'CS History', 12: 'CS Mystery',
  15: 'JOJ Šport', 16: 'JOJ 24', 114: 'JOJ Svet', 180: 'JOJ Šport 2',
};
const DRUHY_JOJ: Record<string, Druh> = { movie: 'film', news: 'spravy', series: 'serial' };
const NAJVIAC_OPIS = 420;

/** Dlhý text skráti na konci vety. */
function skrat(t: string): string {
  if (t.length <= NAJVIAC_OPIS) return t;
  const kus = t.slice(0, NAJVIAC_OPIS), veta = Math.max(kus.lastIndexOf('. '), kus.lastIndexOf('! '), kus.lastIndexOf('? '));
  return veta > 120 ? kus.slice(0, veta + 1) : `${kus.slice(0, kus.lastIndexOf(' '))} …`;
}

const mena = (t: string) => t.replace(/\s+a (?:ďalší|další)\.?\s*$/, '').split(/,\s*|\s+a\s+/).map((x) => x.trim().replace(/(\p{Ll})\.$/u, '$1')).filter((x) => /^\p{Lu}[\p{L}.'’´ -]{2,40}$/u.test(x));

/** Opis má riadky: dej, „Americká komédia (1992).“, „Hrajú: …“, „Réžia: …(83min)“. */
function opisJoj(text: string): Pick<Polozka, 'opis' | 'ludia' | 'dlzka'> {
  const dej: string[] = [], ludia: string[] = [];
  let dielo = '', dlzka = 0;
  for (const r of text.split(/\r?\n/).map(textZoStranky).filter(Boolean)) {
    const riadok = r.replace(/\((\d{2,3}) ?min\.?\)/, (_, m: string) => { dlzka = Number(m); return ''; }).trim();
    const osoby = prvy(riadok, /^(?:Hraj[úí]|Účinkuj[úí]|R[ée][žz]i[ae]):?\s+(?=\p{Lu})(.+)$/u);
    if (osoby) ludia.push(...mena(osoby));
    else if (riadok.length < 160 && /\((?:19|20)\d{2}\)/.test(riadok)) dielo = riadok;
    else dej.push(riadok);
  }
  const opis = [skrat(dej.join(' ')), dielo].filter(Boolean).join(' ');
  return { ...(opis ? { opis } : {}), ...(ludia.length ? { ludia: [...new Set(ludia)].slice(0, 12) } : {}), ...(dlzka ? { dlzka } : {}) };
}

const joj: ZdrojStranok = {
  id: 'joj', nazov: 'JOJ', dniVpred: 9,
  citaj(text) {
    let stanice: unknown;
    try { stanice = JSON.parse(text); } catch { return []; }
    const v: Polozka[] = [];
    for (const [cislo, stanica] of Object.entries(STANICE_JOJ)) {
      const riadky = (stanice as Record<string, unknown> | null)?.[cislo];
      if (!Array.isArray(riadky)) continue;
      for (const r of riadky as Record<string, unknown>[]) {
        const t = (k: string) => (typeof r?.[k] === 'string' ? r[k] as string : '');
        const od = Date.parse(t('start_at')), konci = Date.parse(t('end_at')), nazov = textZoStranky(t('title'));
        if (!Number.isFinite(od) || !nazov) continue;
        const p: Polozka = { stanica, od, nazov, ...opisJoj(t('description')) };
        if (konci > od) p.do = konci;
        const podnazov = textZoStranky(t('episode_title'));
        if (podnazov && podnazov !== nazov) p.podnazov = podnazov;
        const relacia = r.show as { type?: string; url?: string } | null;
        const odkaz = [t('url'), relacia?.url].find((u) => typeof u === 'string' && /^https:\/\/[a-z]+\.joj\.(?:sk|cz)\/[\w/.-]*$/.test(u));
        if (odkaz) p.odkaz = odkaz;
        if (r.is_premiere === true) p.premiera = true;
        if (r.is_live === true) p.nazivo = true;
        const druh = druhStanice(stanica, nazov) ?? DRUHY_JOJ[relacia?.type ?? ''];
        if (druh) p.druh = druh;
        v.push(p);
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- TA3

const ta3: ZdrojStranok = {
  id: 'ta3', nazov: 'TA3', dniVpred: 7, naraz: true,
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [znacka, cast] of rozdel(html, /<div id="day-(\d{4}-\d{2}-\d{2})"/g)) {
      if (znacka[1] !== den) continue;
      for (const [li, telo] of rozdel(cast, /<li class="program_item\b[^>]*\bdata-timestart="(\d{9,11})"[^>]*\bdata-timeend="(\d{9,11})"[^>]*>/g)) {
        const nazov = textZoStranky(prvy(telo, /class="program_name"[^>]*>([\s\S]*?)<\/span>/) ?? '');
        if (!nazov) continue;
        const od = Number(li[1]) * 1000, konci = Number(li[2]) * 1000;
        const p: Polozka = { stanica: 'TA3', od, nazov, ...(konci > od ? { do: konci } : {}) };
        const opis = skrat(textZoStranky(prvy(telo, /class="program_description"[^>]*>([\s\S]*?)<\/p>/) ?? ''));
        if (opis) p.opis = opis;
        const druh = druhStanice('TA3', nazov);
        if (druh) p.druh = druh;
        v.push(p);
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- Barrandov

/** „Rosalinda (66)“, „Koncert (1,2)“: v zátvorke je číslo časti. Rok sa neberie. */
function bezCasti(nazov: string): { nazov: string; cast?: number } {
  const m = nazov.match(/^(.*\S)\s*\((\d{1,3})(?:\s*[,–-]\s*\d{1,3})*\)$/);
  return m ? { nazov: m[1], cast: Number(m[2]) } : { nazov };
}

const STANICE_BARRANDOV: Record<string, string> = { tv: 'TV Barrandov', kino: 'Kino Barrandov', krimi: 'Krimi Barrandov' };
const barrandov: ZdrojStranok = {
  id: 'barrandov', nazov: 'Barrandov', dniVpred: 6, naraz: true, bezVcerajska: true,
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [panel, cast] of rozdel(html, /<section class="prog__day-panel" data-day="(\d{4}-\d{2}-\d{2})"/g)) {
      if (panel[1] !== den) continue;
      for (const [stlpec, riadky] of rozdel(cast, /<div class="prog__col [^"]*" data-chan="(\w+)"/g)) {
        const stanica = STANICE_BARRANDOV[stlpec[1]];
        if (!stanica) continue;
        let posledna: Polozka | undefined;
        for (const [li, telo] of rozdel(riadky, /<li class="prog__item[^"]*" data-start="(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2})/g)) {
          const od = casUNas(li[1], Number(li[2]) * 60 + Number(li[3]));
          const obsah = prvy(telo, /class="prog__main"[^>]*>([\s\S]*?)<\/div>/) ?? '', cely = textZoStranky(obsah);
          // „Konec vysílání“ nie je relácia, iba ukončí predošlú.
          if (/^konec vys/i.test(cely)) { if (posledna) posledna.do = od; posledna = undefined; continue; }
          if (!cely) continue;
          const p: Polozka = { stanica, od, ...bezCasti(cely) };
          const cesta = prvy(obsah, /href="(\/porad\/[\w/-]+)"/);
          if (cesta) p.odkaz = `https://barrandov.tv${cesta}`;
          const druh = druhStanice(stanica, p.nazov);
          if (druh) p.druh = druh; else if (stlpec[1] !== 'kino') p.kategorie = [];
          v.push(posledna = p);
        }
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- TV Noe

const noe: ZdrojStranok = {
  id: 'noe', nazov: 'TV Noe', dniVpred: 7,
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [blok, cast] of rozdel(html, /<div class="time-divider"[^>]*>/g)) {
      const hodina = prvy(blok[0], /id="blok-(\d{2})00"/);
      if (!hodina) continue;
      // Posledný blok dňa je už po polnoci.
      const zajtra = hodina === '00' ? 1440 : 0;
      for (const [stlpec, telo] of rozdel(cast, /<div class="program-col([^"]*)">/g)) {
        const stanica = /noeplus/.test(stlpec[1]) ? 'TV Noe+' : 'TV Noe';
        for (const [odkaz, karta] of rozdel(telo, /<(?:a|div)\b[^>]*class="program-item"[^>]*>/g)) {
          const zaciatok = cas(prvy(karta, /class="program-item-time"[^>]*>([^<]*)/));
          const nazov = textZoStranky(prvy(karta, /class="program-item-title"[^>]*>([\s\S]*?)<\/span>/) ?? '');
          if (!zaciatok || !nazov) continue;
          const p: Polozka = { stanica, od: casUNas(den, zaciatok[0] * 60 + zaciatok[1] + zajtra), nazov, kategorie: [] };
          const podnazov = textZoStranky(prvy(karta, /class="program-item-sub"[^>]*>([\s\S]*?)<\/span>/) ?? '');
          if (podnazov && podnazov !== nazov) p.podnazov = podnazov;
          const cesta = prvy(odkaz[0], /href="(\/porad\/[\w-]+)"/);
          if (cesta) p.odkaz = `https://www.tvnoe.cz${cesta}`;
          if (/\btag-premiere\b/.test(karta)) p.premiera = true;
          if (/\btag-live\b/.test(karta)) p.nazivo = true;
          const druh = druhStanice(stanica, nazov);
          if (druh) p.druh = druh;
          v.push(p);
        }
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- Rebel a Relax

/** Dve stanice jedného vysielateľa, stránky majú rovnakú stavbu. */
const slucka = (id: string, nazov: string, server: string): ZdrojStranok => ({
  id, nazov, dniVpred: 8, bezVcerajska: true,
  citaj(html, den) {
    const [r, m, d] = den.split('-').map(Number);
    if (!new RegExp(`<h2[^>]*>[^<]* ${d}\\. ?${m}\\. ?${r}`).test(html)) return [];
    const v: Polozka[] = [], kedy = dniStanice(den, false);
    for (const [, riadok] of rozdel(prvy(html, /<tbody>([\s\S]*?)<\/tbody>/) ?? '', /<tr>/g)) {
      const zaciatok = cas(prvy(riadok, /<td[^>]*>([^<]*)/)), relacia = textZoStranky(prvy(riadok, /<th[^>]*>[\s\S]*?<span[^>]*>([\s\S]*?)<\/span>/) ?? '');
      if (!zaciatok || !relacia) continue;
      const p: Polozka = { stanica: nazov, od: kedy(...zaciatok), nazov: relacia, slucka: true, kategorie: [], odkaz: `https://${server}/program/?den=${den}` };
      const druh = druhStanice(nazov, relacia);
      if (druh) p.druh = druh;
      v.push(p);
    }
    return v;
  },
});

// ---------------------------------------------------------------- Minimax, Film+ a JimJam

/** Prázdna hodnota prichádza ako prázdne pole, jedno meno ako text a viac mien ako zoznam. */
const slovo = (x: unknown): string => (typeof x === 'string' ? textZoStranky(x) : '');
const osoby = (x: unknown): string[] => {
  const m = (x as { NAME?: unknown } | null)?.NAME;
  return (Array.isArray(m) ? m : [m]).map(slovo).filter(Boolean);
};
const cislo = (x: unknown): number | undefined => Number(slovo(x)) || undefined;

/** Stanice jednej skupiny majú rovnakú stavbu stránky aj údajov. */
const zoSkupiny = (id: string, nazov: string, server: string, o: Partial<ZdrojStranok> & { druh?: Druh }): ZdrojStranok => ({
  id, nazov, dniVpred: 7, skupina: 'amc', ...o,
  citaj(text, den) {
    let dni: unknown;
    try { dni = JSON.parse(text); } catch { return []; }
    const riadky = Array.isArray(dni) && Array.isArray(dni[0]) ? dni[0] as Record<string, unknown>[] : [];
    const v: Polozka[] = [];
    for (const r of riadky) {
      const [kedy, hodiny] = slovo(r?.PROGRAM_DATETIME).split(' '), zaciatok = cas(hodiny), relacia = slovo(r?.EPG_NAME);
      // Server občas pošle iný deň, než o aký sme žiadali.
      if (kedy !== den || !zaciatok || !relacia) continue;
      const p: Polozka = { stanica: nazov, od: casUNas(den, zaciatok[0] * 60 + zaciatok[1]), nazov: relacia, odkaz: `https://${server}/epg` };
      const povodny = slovo(r.EPG_ORIG_NAME), podnazov = slovo(r.EPISODE_NAME), opis = skrat(slovo(r.EPISODE_SYNOPSIS) || slovo(r.EPG_SYNOPSIS));
      if (povodny && hladkaj(povodny) !== hladkaj(relacia)) p.povodny = povodny;
      if (podnazov && podnazov !== relacia) p.podnazov = podnazov;
      if (opis) p.opis = opis;
      const ludia = [...osoby(r.CASTS), ...osoby(r.DIRECTORS)];
      if (ludia.length) p.ludia = [...new Set(ludia)];
      p.rok = cislo(r.PROD_YEAR); p.dlzka = cislo(r.DURATION); p.cast = cislo(r.EPISODE_NO);
      if (p.cast) p.seria = cislo(r.SEASON);
      if (slovo(r.LIVE_FLAG) === '1') p.nazivo = true;
      if (slovo(r.AUDIODESCRIPTION_FLAG) === '1') p.audiokomentar = true;
      if (o.druh) p.druh = o.druh;
      p.kategorie = [...zanreZTextu(hladkaj(opis)), ...(!p.cast && (p.dlzka ?? 0) >= 60 ? ['film'] : [])];
      v.push(p);
    }
    return v;
  },
});

// ---------------------------------------------------------------- TV Lux

const lux: ZdrojStranok = {
  id: 'lux', nazov: 'TV Lux', dniVpred: 7, archiv: true,
  citaj(html, den) {
    const v: Polozka[] = [], kedy = dniStanice(den, false);
    for (const [, karta] of rozdel(html, /<div class="program-item">/g)) {
      const zaciatok = cas(prvy(karta, /<div class="hour">\s*<p>([^<]*)/));
      const [nazov, ...dalej] = textZoStranky(prvy(karta, /<h4[^>]*>([\s\S]*?)<\/h4>/) ?? '').split(' / ');
      if (!zaciatok || !nazov) continue;
      const p: Polozka = { stanica: 'TV Lux', od: kedy(...zaciatok), nazov };
      if (dalej.length) p.podnazov = dalej.join(' / ');
      const opis = skrat(textZoStranky((prvy(karta, /class="desc-wrapper">([\s\S]*?)(?:<div class="d-flex|<div class="reprizes-list|$)/) ?? '')));
      if (opis) p.opis = opis;
      const udaj = (k: string) => textZoStranky(prvy(karta, new RegExp(`class="reprizes-list">${k}:([\\s\\S]*?)</div>`)) ?? '');
      const rok = Number(udaj('Rok'));
      if (rok > 1900 && rok < 2100) p.rok = rok;
      const krajiny = najdiKrajiny(udaj('Krajina').split(/,\s*/));
      if (krajiny.length) p.krajiny = krajiny;
      const rezia = mena(udaj('Réžia'));
      if (rezia.length) p.ludia = rezia;
      const cesta = prvy(karta, /href="(\/relacia\/[\w-]+)"/);
      if (cesta) p.odkaz = `https://www.tvlux.sk${cesta}`;
      const znacky = prvy(karta, /<div class="icon">([\s\S]*?)<\/div>/) ?? '';
      if (/title="Premiéra"/.test(znacky)) p.premiera = true;
      if (/cparam_live/.test(znacky)) p.nazivo = true;
      if (/>ST</.test(znacky)) p.titulky = true;
      if (/>AD</.test(znacky)) p.audiokomentar = true;
      // Dlhé vysielania sú tu väčšinou bohoslužby a diskusie, preto film iba tam, kde to stanica povie.
      const text = hladkaj(`${nazov}. ${p.podnazov ?? ''}. ${opis.slice(0, 200)}`);
      p.kategorie = zanreZTextu(text);
      if (/\b(?:hran[yi]|celovecern[yi]|zivotopisn[yi]|animovan[yi]) film\b/.test(text)) p.kategorie.push('film');
      const druh = druhStanice('TV Lux', nazov);
      if (druh) p.druh = druh;
      v.push(p);
    }
    return v;
  },
};

// ---------------------------------------------------------------- Film Europe

const filmeurope: ZdrojStranok = {
  id: 'filmeurope', nazov: 'Film Europe', dniVpred: 8, archiv: true,
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [znacka, cast] of rozdel(html, /<div class="europe[^"]*" id="film_europe(_plus)?"/g)) {
      const stanica = znacka[1] ? 'Film Europe+' : 'Film Europe', kedy = dniStanice(den, false);
      for (const [, riadok] of rozdel(cast, /<div class="line">/g)) {
        const zaciatok = cas(prvy(riadok, /class="time">([^<]*)/));
        const [hlava, udaje = ''] = (prvy(riadok, /class="box">([\s\S]*?)<\/div>/) ?? '').split(/<br\s*\/?>/);
        const cely = textZoStranky(hlava);
        if (!zaciatok || !cely) continue;
        const diel = cely.match(/^(.*\S)\s+(\d{1,3})\/\d{1,3}$/);
        const p: Polozka = { stanica, od: kedy(...zaciatok), nazov: diel ? diel[1] : cely, ...(diel ? { cast: Number(diel[2]) } : {}) };
        // „2014, Belgie, Francúzsko, Komedie, rodinný“
        const [prve, ...slova] = textZoStranky(udaje).split(/,\s*/);
        const rok = Number(prve);
        if (rok > 1900 && rok < 2100) p.rok = rok;
        const krajiny = najdiKrajiny(slova);
        if (krajiny.length) p.krajiny = krajiny;
        p.kategorie = [...slova.filter((s) => !najdiKrajiny([s]).length), ...(diel ? ['serial'] : ['film'])];
        const cesta = prvy(hlava, /href="(\/[a-z]{2}\/[\w/-]+)"/);
        if (cesta) p.odkaz = `https://www.filmeurope.sk${cesta}`;
        v.push(p);
      }
    }
    return v;
  },
};

// ---------------------------------------------------------------- Golf Channel

const golf: ZdrojStranok = {
  id: 'golf', nazov: 'Golf Channel', dniVpred: 9,
  citaj(html, den) {
    // Keď stránka deň nemá, ukáže iný. Taký sa nesmie uložiť pod zlým dátumom.
    if (!new RegExp(`<option value="\\?day=${den}"\\s+selected`).test(html)) return [];
    const v: Polozka[] = [], kedy = dniStanice(den, false);
    for (const [, karta] of rozdel(html, /<div class="program-item">/g)) {
      const zaciatok = cas(prvy(karta, /class="program-item__time">([^<]*)/));
      const nazov = textZoStranky(prvy(karta, /class="program-item__title[^"]*">([\s\S]*?)<\/h4>/) ?? '');
      if (!zaciatok || !nazov) continue;
      const p: Polozka = { stanica: 'Golf Channel', od: kedy(...zaciatok), nazov, druh: 'sport' };
      const podnazov = textZoStranky(prvy(karta, /class="program-item__subtitle">([\s\S]*?)<\/p>/) ?? '');
      if (podnazov) p.podnazov = podnazov;
      const znacky = textZoStranky(prvy(karta, /class="program-item__info">([\s\S]*?)<\/div>/) ?? '');
      if (/premiéra/i.test(znacky)) p.premiera = true;
      if (/živě|live/i.test(znacky)) p.nazivo = true;
      v.push(p);
    }
    return v;
  },
};

// ---------------------------------------------------------------- ORF

const SPRAVY_ORF = /^(?:zib\b|zeit im bild|bundesland heute|wetter|text aktuell|sport aktuell|aktuell|.*nachrichten)/;
const SPORT_ORF = /^(?:sport\b|fis\b|fu(?:ss|ß)ball\b|formel 1|eishockey\b|ski(?:springen)?\b|biathlon\b|tennis\b)/;
/** Kratšia medzera medzi reláciami je reklama alebo upútavka. */
const REKLAMA = 10 * MINUTA;

const orf = (id: string, stanica: string, dniVpred: number, druh?: Druh): ZdrojStranok => ({
  id, nazov: 'ORF', dniVpred, bezVcerajska: true, skupina: 'orf',
  citaj(html, den) {
    const v: Polozka[] = [];
    for (const [li, telo] of rozdel(html, /<li\b[^>]*\bclass="broadcast"[^>]*\bdata-start-time="([^"]+)"[^>]*\bdata-end-time="([^"]+)"[^>]*>/g)) {
      const [od, konci] = [li[1], li[2]].map((t) => Math.floor(Date.parse(t) / MINUTA) * MINUTA);
      const nazov = textZoStranky(prvy(telo, /class="series-title"[^>]*>([\s\S]*?)<\/div>/) ?? '');
      if (!nazov || !Number.isFinite(od)) continue;
      const p: Polozka = { stanica, od, nazov: nazov.replace(/^LIVE /, ''), ...(konci > od ? { do: konci } : {}) };
      if (nazov.startsWith('LIVE ')) p.nazivo = true;
      // „Die kranken Schwestern (9/36)“, „Folge 100“
      const podnazov = textZoStranky(prvy(telo, /class="episode-title"[^>]*>([\s\S]*?)<\/div>/) ?? '').replace(/^Folge (\d{1,4})$|\s*\((\d{1,3})\/\d{1,3}\)$/, (_, a?: string, b?: string) => { p.cast = Number(a ?? b); return ''; });
      if (podnazov && podnazov !== nazov) p.podnazov = podnazov;
      // „Krimi GBR/ITA/USA 2023“
      const udaje = textZoStranky(prvy(telo, /class="meta-data"[^>]*>([\s\S]*?)<\/div>/) ?? '').match(/^(.*?)\s*\b([A-Z]{3}(?:\/[A-Z]{3})*)?\s*((?:19|20)\d{2})?$/);
      const typ = udaje?.[1] ?? '';
      p.kategorie = typ ? [typ] : [];
      if (udaje?.[2]) p.krajiny = najdiKrajiny(udaje[2].split('/'));
      if (udaje?.[3]) p.rok = Number(udaje[3]);
      if (druh) p.druh = druh;
      else if (SPRAVY_ORF.test(hladkaj(nazov))) p.druh = 'spravy';
      else if (SPORT_ORF.test(p.nazov.toLowerCase())) p.druh = 'sport';
      else if (/^(?:Zeichentrick|Puppenspiel)/.test(typ)) p.druh = 'deti';
      if (/premiere|neue folge/i.test(prvy(telo, /class="title-prefix"[^>]*>([\s\S]*?)<\/div>/) ?? '')) p.premiera = true;
      if (/\bmeta-ut\b/.test(telo)) p.titulky = true;
      if (/\bmeta-audio-description\b/.test(telo)) p.audiokomentar = true;
      const cesta = prvy(telo, /class="series-title"[^>]*>\s*<a href="([\w-]+\.html)"/);
      if (cesta) p.odkaz = `https://tv.orf.at/program/${id}/${cesta}`;
      // „Naomi Scott (Jasmin), Will Smith (Dschinni)“ pod fotkou filmu
      const popis = textZoStranky(prvy(telo, /class="caption"[^>]*>([\s\S]*?)<\/figcaption>/) ?? '');
      if (/^(?:\p{Lu}[^(),]+ \([^()]+\)(?:, |\.?$))+$/u.test(popis)) p.ludia = mena(popis.replace(/ \([^()]+\)/g, ''));
      v.push(p);
    }
    // Vysielací deň je od šiestej do šiestej, prvá relácia je teda vždy zo žiadaného dňa.
    if (!v.length || new Date(v[0].od + posunPasma(v[0].od)).toISOString().slice(0, 10) !== den) return [];
    v.forEach((p, i) => { const dalsia = v[i + 1]?.od; if (p.do !== undefined && dalsia > p.do && dalsia - p.do <= REKLAMA) p.do = dalsia; });
    return v;
  },
});

const VSETKY: ZdrojStranok[] = [
  stvr, joj, ta3, lux, ct, barrandov,
  slucka('rebel', 'Rebel', 'tvrebel.cz'), slucka('relax', 'Relax', 'televizerelax.cz'),
  noe, filmeurope,
  zoSkupiny('filmplus', 'Film+', 'filmplustv.cz', {}),
  zoSkupiny('minimax', 'Minimax', 'minimaxcz.tv', { druh: 'deti' }),
  zoSkupiny('jimjam', 'JimJam', 'pe.jimjam.tv', { druh: 'deti', bezVcerajska: true }),
  golf,
  orf('orf1', 'ORF 1', 5), orf('orf2', 'ORF 2', 5), orf('orf3', 'ORF III', 3), orf('orfs', 'ORF Sport+', 3, 'sport'), orf('kids', 'ORF Kids', 3, 'deti'),
];
export const ZDROJE_STRANOK: ZdrojStranok[] = VSETKY.map((z) => ({ ...z, citaj: (html, den) => z.citaj(bezNeuzavretych(html), den) }));

// ---------------------------------------------------------------- druh relácie

const SPRAVY = /^(?:hl(?:avne|avni)? )?(?:spravy|zpravy|udalosti|pocasie|pocasi|predpoved|sportove noviny|branky body vteriny|goly body sekundy|zpravicky)\b/;

function druhStanice(stanica: string, nazov: string): Druh | undefined {
  const s = hladkaj(stanica), n = hladkaj(nazov).replace(/[^a-z0-9]+/g, ' ').trim();
  if (/\bsport( \d)?$/.test(s)) return 'sport';
  if (SPRAVY.test(n)) return 'spravy';
  return s === 'ct :d' || s === 'jojko' ? 'deti' : undefined;
}

/** Slová, ktorými stanice pomenujú druh a žáner. Prvé platia kdekoľvek v opise, druhé by v deji bývali náhodou. */
const ISTE = /\b(?:pohadk|rozpravk|komedi|veselohr|krimi|detektivk|thriller|triler|horor|western|sci-?fi|dokument|sitcom|animovan|cestopis|koncert|balet|muzikal|zivotopisn|talk ?show|soutezn|sutazn)\w*/g;
const zanreZTextu = (hladky: string): string[] => [...hladky.matchAll(ISTE)].map((m) => m[0]);
const IBA_PRI_DIELE = /\b(?:dram(?:a|at|e|u|y|aticky|aticka)\b|fantasy|fantazijn|akcn|rodinn|sitkom|publicisti|serial|kreslen|oper[ayu]\b|valecn|vojnov|dobrodruzn|romantick|historick|detektivn|kriminaln)\w*/g;
const PRIRODA = /\b(?:prirod|zvirat|zvirec|zvierat|zvierac|divocin)\w*/;
const ZA_KATEGORIU: Record<string, string> = { sitkom: 'sitcom', veselohr: 'komedia', muzikal: 'hudba', talk: 'talkshow', kriminaln: 'krimi', soutezn: 'soutez', sutazn: 'sutaz' };
/** Dlhé vysielania, ktoré filmom nie sú. */
const NIE_FILM = /\b(?:koncert|balet|silvest|galavecer|gala|finale|superstar|studio|prenos|zive|nazivo|omsa|mse|bohosluzb|volb|volby|pecie|peceme|vysielani|vysilani|panorama|teleshopping)\w*/;

/** Kategórie z bežnej vety opisu. Rok v zátvorke prezrádza, že ide o dielo. */
function kategorieZOpisu(p: Polozka, rok: number | undefined, minuty: number): string[] {
  const text = hladkaj(`${p.nazov}. ${p.podnazov ?? ''}. ${(p.opis ?? '').slice(0, 600)}`);
  // Veta s rokom hovorí presne, čo to je: „Britský kriminálny seriál (2013)“ filmom nie je.
  const pred = hladkaj(p.opis ?? '').split(`(${rok})`), veta = rok ? pred.slice(0, -1).join(' ').split(/[.!?] /).pop()!.slice(-160) : '';
  const najdi = (t: string) => [...t.matchAll(ISTE), ...t.matchAll(IBA_PRI_DIELE)].map((m) => m[0]);
  const zVety = najdi(veta);
  const slova = zVety.length ? zVety : [...text.matchAll(ISTE), ...text.slice(0, 90).matchAll(IBA_PRI_DIELE)].map((m) => m[0]);
  const v = [...new Set(slova.map((x) => Object.entries(ZA_KATEGORIU).find(([k]) => x.startsWith(k))?.[1] ?? x))];
  const dielo = rok !== undefined || /\bfilm(?:u|y|e)?\b/.test(text);
  const inyTvar = /\b(?:serial|sitcom|sitkom|relaci|publicisti|show|sou|magazin|cyklus)\w*/.test(veta);
  if (p.cast === undefined && !inyTvar && minuty >= (dielo ? 70 : 80) && !NIE_FILM.test(text.slice(0, 160))) v.push('film');
  if (!v.length && PRIRODA.test(text)) v.push('priroda');
  return v;
}

/** „klasické americké komedie“: krajina je prídavné meno tesne pred žánrom. */
function krajinyZOpisu(opis: string): string[] {
  const v: string[] = [];
  for (const m of hladkaj(opis).matchAll(/((?:[a-z-]+ ){1,3})(?:film|komedi|dram|thriller|triler|serial|pohadk|rozpravk|horor|western|krimi|detektiv|dokument|muzikal|zivotopis)/g))
    for (const s of m[1].split(/[ -]+/)) if (/[sc]k(?:y|a|e|eho|emu|em|ou|ym|ej|o)$/.test(s)) {
      const k = kodKrajiny(s);
      if (k && !v.includes(k)) v.push(k);
    }
  return v;
}

// ---------------------------------------------------------------- program

/** Z riadkov viacerých dní a zdrojov poskladá program. Koniec je začiatok ďalšej relácie. */
export function zlozZoStranok(polozky: Polozka[]): Program {
  const podla = new Map<string, Map<number, Polozka>>();
  for (const p of polozky) {
    const s = podla.get(p.stanica) ?? new Map<number, Polozka>();
    podla.set(p.stanica, s);
    if (!s.has(p.od)) s.set(p.od, p);
  }
  const stanice: Stanica[] = [], relacie = new Map<string, Relacia[]>();
  for (const [nazov, riadky] of podla) {
    const id = hladkaj(nazov).replace(/\+/g, 'plus').replace(/[^a-z0-9]+/g, '');
    const z = zaradStanicu(id, nazov);
    stanice.push({ id, nazov, ...(z.krajina ? { krajina: z.krajina } : {}), poradie: z.poradie, ...(z.idStanice ? { idStanice: z.idStanice } : {}) });
    // Čo beží cez polnoc, uvádza stránka ďalšieho dňa znova od 0:00.
    const zoradene = [...riadky.values()].sort((a, b) => a.od - b.od).filter((p, i, a) => {
      const q = a[i - 1];
      return !q || q.do !== undefined || p.nazov !== q.nazov || p.podnazov !== q.podnazov || p.cast !== q.cast || p.od - q.od > 5 * HODINA || (p.od + posunPasma(p.od)) % DEN !== 0;
    });
    relacie.set(id, zoradene.map((p, i) => {
      const dalsia = zoradene[i + 1]?.od;
      if (p.do !== undefined) return relacia(id, p, dalsia === undefined ? p.do : Math.min(p.do, dalsia));
      // Za poslednou reláciou alebo pred medzerou v dňoch platí jej vlastná dĺžka.
      const koniec = dalsia !== undefined && dalsia - p.od <= (p.slucka ? DEN : 8 * HODINA) ? dalsia : p.od + (p.dlzka ?? 60) * MINUTA;
      return relacia(id, p, koniec);
    }));
  }
  const poradie = zoradStanice(stanice);
  return { stanice: poradie, relacie: poradie.flatMap((s) => relacie.get(s.id)!) };
}

function relacia(id: string, p: Polozka, koniec: number): Relacia {
  const { stanica: _stanica, od, do: _do, dlzka, druh, slucka: _slucka, kategorie: dane, rok: danyRok, krajiny: daneKrajiny, ...udaje } = p;
  const rok = Number([...(p.opis ?? '').matchAll(/\(((?:19|20)\d{2})\)/g)].pop()?.[1]) || undefined;
  const minuty = dlzka ?? Math.round((koniec - od) / MINUTA);
  const kategorie = dane ?? kategorieZOpisu(p, rok, minuty);
  const r: Relacia = {
    id: `${id}@${od}`, stanica: id, od, do: koniec, ...udaje,
    druh: druh ?? najdiDruh(kategorie, minuty, p.cast !== undefined), zanre: najdiZanre(kategorie),
  };
  if (danyRok ?? rok) r.rok = danyRok ?? rok;
  const krajiny = daneKrajiny ?? (rok ? krajinyZOpisu(p.opis!) : []);
  if (krajiny.length) r.krajiny = krajiny;
  doplnZTextu(r);
  if (dlzka && r.druh === 'film') r.dlzkaFilmu = dlzka;
  return r;
}
