// SPDX-License-Identifier: Apache-2.0
import type { Relacia } from '../../../03-data/schema/program.ts';
import { hladkaj } from '../hladanie/text.ts';

/**
 * Krajina výroby. Programy ju uvádzajú rôzne: samostatným údajom
 * („Slovensko“), alebo iba na začiatku opisu („Rozprávka SR (1999)“).
 * CS je Československo.
 */
const KRAJINY: [kod: string, nazov: string, vzor: RegExp][] = [
  ['CS', 'Československo', /^(cssr|csr|csfr|cs|xc|csk|cshh|ceskoslovensk\w*|czechoslovak\w*|tschechoslowak\w*|czechoslowac\w*|csehszlovak\w*)$/],
  ['SK', 'Slovensko', /^(sr|sk|svk|slovensk\w*( republika)?|slovak\w*( republic)?|slowak\w*|slowacja|szlovak\w*)$/],
  ['CZ', 'Česko', /^(cr|cz|cze|cesk\w*( republika)?|czech\w*( republic)?|tschech\w*|czechy|csehorszag)$/],
  ['PL', 'Poľsko', /^(pl|pol|polsk\w*|poland|polen|lengyel\w*)$/],
  ['HU', 'Maďarsko', /^(hu|hun|madarsk\w*|hungary|ungarn|wegry|magyar\w*)$/],
  ['US', 'USA', /^(us|usa|spojene staty( americke)?|spojene staty|united states( of america)?|vereinigte staaten|stany zjednoczone|americk\w*)$/],
  ['GB', 'Veľká Británia', /^(gb|gbr|uk|vb|velka britani[ae]|united kingdom|great britain|england|anglia|anglie|wielka brytania|grossbritannien|britsk\w*)$/],
  ['DE', 'Nemecko', /^(de|deu|ger|srn|nsr|nemeck\w*|germany|deutschland|niemcy|west germany)$/],
  ['DD', 'NDR', /^(dd|ndr|ddr|east germany)$/],
  ['FR', 'Francúzsko', /^(fr|fra|francuzsk\w*|franci?e|francouz?sk\w*|france|frankreich|francja)$/],
  ['IT', 'Taliansko', /^(it|ita|taliansk\w*|itali[ea]|italsk\w*|italy|italien|wlochy)$/],
  ['AT', 'Rakúsko', /^(at|aut|rakou?sk\w*|austria|osterreich)$/],
  ['ES', 'Španielsko', /^(es|esp|spanielsk\w*|spanelsk\w*|spain|spanien|hiszpania)$/],
  ['SU', 'ZSSR', /^(su|zssr|sssr|ussr|soviet union|sovietsk\w*|sovetsk\w*)$/],
  ['RU', 'Rusko', /^(ru|rus|rusk[oaye]\w*|russia)$/],
  ['CA', 'Kanada', /^(ca|can|kanad\w*|canada)$/], ['AU', 'Austrália', /^(au|aus|australi\w*|australsk\w*)$/],
  ['JP', 'Japonsko', /^(jp|jpn|japonsk\w*|japan)$/], ['KR', 'Južná Kórea', /^(kr|kor|juzna korea|jizni korea|korejsk\w*|south korea)$/],
  ['SE', 'Švédsko', /^(se|swe|svedsk\w*|sweden)$/], ['DK', 'Dánsko', /^(dk|dnk|dansk\w*|denmark)$/], ['NO', 'Nórsko', /^(no|nor|norsk\w*|norway)$/],
  ['FI', 'Fínsko', /^(fi|fin|finsk\w*|finland)$/], ['BE', 'Belgicko', /^(be|bel|belgick\w*|belgi[ea]|belgium)$/], ['NL', 'Holandsko', /^(nl|nld|holandsk\w*|nizozemsk\w*|netherlands)$/],
  ['CH', 'Švajčiarsko', /^(ch|che|svajciarsk\w*|svycarsk\w*|switzerland)$/], ['IE', 'Írsko', /^(ie|irl|irsk\w*|ireland)$/], ['UA', 'Ukrajina', /^(ua|ukr|ukrajin\w*|ukraine)$/],
  ['YU', 'Juhoslávia', /^(yu|yug|juhoslav\w*|jugoslav\w*|yugoslavia)$/], ['IN', 'India', /^(ind|indi[ae]|indick\w*)$/], ['CN', 'Čína', /^(cn|chn|cin[ae]|cinsk\w*|china)$/],
  ['GR', 'Grécko', /^(gr|grc|greck\w*|reck[oay]\w*|greece)$/], ['RO', 'Rumunsko', /^(ro|rou|rumunsk\w*|romania)$/], ['BG', 'Bulharsko', /^(bg|bgr|bulharsk\w*|bulgaria)$/],
  ['PT', 'Portugalsko', /^(pt|prt|portugalsk\w*|portugal)$/], ['IS', 'Island', /^(isl|island\w*|iceland)$/], ['LV', 'Lotyšsko', /^(lv|lva|lotyssk\w*|latvia)$/], ['LT', 'Litva', /^(lt|ltu|litv[ay]|litovsk\w*|lithuania)$/], ['EE', 'Estónsko', /^(ee|est|estonsk\w*|estonia)$/],
  ['HK', 'Hongkong', /^(hk|hkg|hong ?kong\w*)$/], ['IR', 'Irán', /^(irn|iran\w*)$/], ['IL', 'Izrael', /^(isr|izrael\w*|israel)$/], ['EG', 'Egypt', /^(egy|egypt\w*)$/], ['TR', 'Turecko', /^(tr|tur|tureck\w*|turkey)$/],
  ['BR', 'Brazília', /^(br|bra|brazil\w*)$/], ['MX', 'Mexiko', /^(mx|mex|mexi[ck]\w*)$/], ['AR', 'Argentína', /^(ar|arg|argentin\w*)$/], ['CL', 'Čile', /^(chl|chile|cile|cilsk\w*)$/], ['NZ', 'Nový Zéland', /^(nz|nzl|nov[oy](?:zelandsk\w*| zeland)|new zealand)$/], ['ZA', 'Južná Afrika', /^(za|zaf|juzna afrika|jizni afrika|jihoafrick\w*|juhoafrick\w*|south africa)$/],
];

export const nazovKrajiny = (kod: string): string => KRAJINY.find(([k]) => k === kod)?.[1] ?? kod;

/** Kód krajiny z názvu alebo skratky; neznáma skratka ostane tak, ako je. */
export function kodKrajiny(text: string): string | null {
  const t = hladkaj(text).replace(/[.()]/g, '').replace(/\s+/g, ' ').trim();
  if (!t) return null;
  return KRAJINY.find(([, , vzor]) => vzor.test(t))?.[0] ?? (/^[A-Z]{2,3}$/.test(text.trim()) ? text.trim() : null);
}

export function najdiKrajiny(texty: string[]): string[] {
  const v: string[] = [];
  for (const t of texty) for (const cast of t.split(/\s*[,/;|&+]\s*|\s+[-–]\s+/)) {
    const k = kodKrajiny(cast);
    if (k && !v.includes(k)) v.push(k);
  }
  return v;
}

const SKRATKY = 'ČSSR|ČSFR|ČSR|SR|ČR|USA|VB|SRN|NSR|NDR|ZSSR|SSSR';
const JEDNA = `(?:${SKRATKY}|Československo|Slovensko|Slovenská republika|Česko|Česká republika|Veľká Británia|Velká Británie|Nemecko|Německo|Francúzsko|Francie|Taliansko|Itálie|Poľsko|Polsko|Maďarsko|Rakúsko|Rakousko|Španielsko|Španělsko|Rusko|Kanada|Austrália|Austrálie|Japonsko|Švédsko|Dánsko|Nórsko|Norsko|Belgicko|Belgie|Írsko|Irsko|Ukrajina)`;
const VIAC = `${JEDNA}(?:\\s*[/,–-]\\s*${JEDNA})*`;
const L = '(?<![\\p{L}\\d])', P = '(?![\\p{L}\\d])';
const S_ROKOM = new RegExp(`${L}(${VIAC})${P}\\s*[,(]*\\s*((?:19|20)\\d{2})${P}`, 'u');
const PO_ROKU = new RegExp(`${L}((?:19|20)\\d{2})\\s*[,/]\\s*(${VIAC})${P}`, 'u');
const NA_ZACIATKU = new RegExp(`^(?:[\\p{L}-]+\\s+){1,4}(${SKRATKY})(?=\\s*[(.,])`, 'u');

/** „Československý film (1976)“, „Britsko-americký triler, 2011“: prídavné meno krajiny hneď pred druhom diela. */
const PRIDAVNE = new RegExp(`^((?:\\p{L}+[sc]ko[-–])*\\p{L}+[sc]k(?:ý|á|é|y|a|e))\\s+(?:[\\p{L}-]+\\s+){0,2}?(?:film|komédi|komedi|drám|dram|seriál|minisér|rozprávk|pohádk|krimi|detektív|thriller|triler|horor|western|muzikál|dokument|životopis|poviedk|povídk|inscenác|inscenac)\\p{L}*(?:\\s+(?!z\\s)\\p{L}+)?(?:\\s*[,(]\\s*|\\s+z roku\\s+)?((?:19|20)\\d{2})?${P}`, 'iu');

/** Krajina a rok zo začiatku opisu. Vo vnútri deja sa nehľadá, tam by išlo o náhodu. */
export function vyrobaZOpisu(opis: string | undefined): { krajiny: string[]; rok?: number } {
  const t = (opis ?? '').normalize('NFC').slice(0, 160);
  let m = t.match(S_ROKOM);
  if (m) return { krajiny: najdiKrajiny([m[1]]), rok: Number(m[2]) };
  m = t.match(PO_ROKU);
  if (m) return { krajiny: najdiKrajiny([m[2]]), rok: Number(m[1]) };
  const rok = t.slice(0, 80).match(/\(((?:19|20)\d{2})\)/);
  m = t.match(PRIDAVNE);
  if (m) {
    const krajiny = najdiKrajiny(m[1].split(/[-–]/));
    if (krajiny.length) return { krajiny, rok: m[2] ? Number(m[2]) : rok ? Number(rok[1]) : undefined };
  }
  return { krajiny: najdiKrajiny([t.match(NA_ZACIATKU)?.[1] ?? '']), rok: rok ? Number(rok[1]) : undefined };
}

/** Československo zaniklo na konci roka 1992. */
export const KONIEC_CS = 1992;

/**
 * Patrí relácia do produkcie danej krajiny? Rozhoduje prvá uvedená krajina,
 * aby sa koprodukcia nerátala všade. Do československej tvorby patrí aj to,
 * čo program označil ako slovenské alebo české a vzniklo do hraničného roku.
 */
export function jeProdukcia(r: Pick<Relacia, 'krajiny' | 'rok'>, kod: string, csDo = KONIEC_CS): boolean {
  const hlavna = r.krajiny?.[0];
  if (!hlavna) return false;
  if (kod !== 'CS') return hlavna === kod;
  if (r.rok !== undefined && r.rok > csDo) return false;
  return r.krajiny!.includes('CS') || (r.rok !== undefined && (hlavna === 'SK' || hlavna === 'CZ'));
}
