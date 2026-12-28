// SPDX-License-Identifier: Apache-2.0
import type { Druh } from '../../../03-data/schema/program.ts';
import { hladkaj } from './text.ts';

/**
 * Slovník druhov a žánrov. Rovnaké vzory čítajú požiadavku diváka
 * aj kategórie zo súborov EPG v slovenčine, češtine, poľštine,
 * maďarčine, nemčine a angličtine.
 */
export const DRUHY: { id: Druh; nazov: string; vzor: RegExp }[] = [
  { id: 'film', nazov: 'Film', vzor: /^(film(y|u|ov|ova|mek)?|movies?|jatekfilm|[a-z-]+film)$/ },
  { id: 'serial', nazov: 'Seriál', vzor: /^(serial(y|u|ov|ova)?|series|serie|sitcom(y|u)?|sorozat|telenovel\w*)$/ },
  { id: 'sport', nazov: 'Šport', vzor: /^(sport\w*|hokej\w*|futbal\w*|fotbal\w*|tenis\w*|cyklistik\w*|biatlon\w*|lyzovani\w*|pilka|labdarugas)$/ },
  { id: 'dokument', nazov: 'Dokument', vzor: /^((kurz)?dokument\w*|documentar\w*|dokumentalny|priroda|prirodopis\w*|cestopis\w*|publicistik\w*|ismeretterjeszto|nature|science)$/ },
  { id: 'deti', nazov: 'Pre deti', vzor: /^(deti|detsk\w*|rozpravk\w*|pohadk\w*|kinder\w*|children\w*|kids|dziec\w*|bajk\w*|gyerek\w*|mese\w*)$/ },
  { id: 'spravy', nazov: 'Správy', vzor: /^(sprav(y|ach|am|ami|odajstv\w*)?|zprav(y|ach|odajstvi)?|news|nachrichten|wiadomosci|hirek|hirado|pocasie|pocasi)$/ },
  { id: 'zabava', nazov: 'Zábava', vzor: /^(zabav\w*|sou|show|sutaz\w*|soutez\w*|reality|talkshow|rozrywk\w*|szorakoztato|unterhaltung|entertainment|varenie|vareni)$/ },
  { id: 'kultura', nazov: 'Kultúra', vzor: /^(kultur\w*|hudb\w*|hudobn\w*|hudebni|koncert\w*|divadl\w*|opera|opern\w*|konzert\w*|balet|music|musik|muzyka|zene|umeni\w*)$/ },
];

export const ZANRE: { id: string; nazov: string; vzor: RegExp }[] = [
  { id: 'krimi', nazov: 'Krimi', vzor: /^(krimi\w*|crime|detektiv\w*|kryminal\w*|bunugyi)$/ },
  { id: 'komedia', nazov: 'Komédia', vzor: /^(komedi\w*|comedy|vesel\w*|vtipn\w*|humor\w*|komodie|vigjatek|smiesn\w*|smiech\w*|zasmia\w*)$/ },
  { id: 'drama', nazov: 'Dráma', vzor: /^(dram(a|y|u|e|ou|am|ach|ami|atick\w*)?|dramat)$/ },
  { id: 'scifi', nazov: 'Sci-fi', vzor: /^(sci-?fi|scifi|science-fiction|vesmir\w*)$/ },
  { id: 'fantasy', nazov: 'Fantasy', vzor: /^(fantasy(-film)?|fantastick\w*|fantazi\w*)$/ },
  { id: 'horor', nazov: 'Horor', vzor: /^(horor\w*|horror|strasideln\w*)$/ },
  { id: 'triler', nazov: 'Triler', vzor: /^(triler\w*|thriller\w*|napinav\w*|napinak\w*)$/ },
  { id: 'akcny', nazov: 'Akčný', vzor: /^(akcn\w*|akcia|action|akcj\w*)$/ },
  { id: 'romanticky', nazov: 'Romantický', vzor: /^(romantick\w*|romant\w*|lask\w*|liebesfilm)$/ },
  { id: 'animovany', nazov: 'Animovaný', vzor: /^(animovan\w*|animati\w*|zeichentrick\w*|kreslen\w*|anime)$/ },
  { id: 'historicky', nazov: 'Historický', vzor: /^(histori\w*|history|dejin\w*)$/ },
  { id: 'vojnovy', nazov: 'Vojnový', vzor: /^(vojn\w*|valecn\w*|valk\w*|war|wojenn\w*)$/ },
  { id: 'western', nazov: 'Western', vzor: /^(western\w*|kovbojk\w*)$/ },
  { id: 'dobrodruzny', nazov: 'Dobrodružný', vzor: /^(dobrodruz\w*|abenteuer\w*|adventure|przygod\w*|kaland\w*)$/ },
  { id: 'rodinny', nazov: 'Rodinný', vzor: /^(rodinn\w*|family|familijn\w*)$/ },
  { id: 'biografia', nazov: 'Biografia', vzor: /^(biograf\w*|zivotopis\w*|biograph\w*|biopic|eletrajz\w*)$/ },
  { id: 'umenie', nazov: 'Umelecké', vzor: /^(umeni\w*|umeleck\w*|arts?|artov\w*|klubov\w*|arthouse|kunst|sztuka|muveszet\w*|vytvarn\w*)$/ },
  { id: 'rozpravka', nazov: 'Rozprávka', vzor: /^(rozpravk\w*|pohadk\w*|fairy|fairytales?|bajk\w*|mese\w*|marchen\w*)$/ },
  { id: 'cestopis', nazov: 'Cestopis', vzor: /^(cestopis\w*|cestovan\w*|travel|podroz\w*|utazas\w*|reise\w*)$/ },
  { id: 'veda', nazov: 'Veda', vzor: /^(ved[ae]|vedeck\w*|science|nauka|naukow\w*|tudomany\w*|wissen\w*)$/ },
  { id: 'priroda', nazov: 'Príroda', vzor: /^(prirod\w*|zvierat\w*|zvirat\w*|nature)$/ },
];

const slova = (t: string) => hladkaj(t).split(/[^a-z0-9-]+/).filter(Boolean);

/** Zistí žánre z ľubovoľného textu kategórie. */
export function najdiZanre(kategorie: string[]): string[] {
  const v = new Set<string>();
  for (const k of kategorie) for (const s of slova(k))
    for (const z of ZANRE) if (z.vzor.test(s)) v.add(z.id);
  return [...v];
}

/** Žánre hraných diel: krátke bez čísla časti býva seriál, dlhé film. */
const HRANE = new Set(['krimi', 'komedia', 'drama', 'scifi', 'fantasy', 'horor', 'triler', 'akcny', 'romanticky', 'western', 'dobrodruzny', 'vojnovy']);

/** Zistí druh relácie. Pri zhode viacerých má prednosť presnejší. */
export function najdiDruh(kategorie: string[], minuty: number, maCast: boolean): Druh {
  const n = new Set<Druh>();
  for (const k of kategorie) for (const s of slova(k))
    for (const d of DRUHY) if (d.vzor.test(s)) n.add(d.id);
  for (const d of ['deti', 'sport', 'spravy', 'dokument'] as Druh[]) if (n.has(d)) return d;
  if (n.has('serial') || (maCast && !n.has('zabava'))) return 'serial';
  if (n.has('film')) return 'film';
  if (n.has('kultura')) return 'kultura';
  if (n.has('zabava')) return 'zabava';
  const zanre = najdiZanre(kategorie);
  return !zanre.length ? 'zabava' : minuty >= 75 ? 'film' : zanre.some((z) => HRANE.has(z)) ? 'serial' : 'zabava';
}

export const nazovZanru = (id: string) => ZANRE.find((z) => z.id === id)?.nazov ?? id;
export const nazovDruhu = (id: Druh) => DRUHY.find((d) => d.id === id)!.nazov;
