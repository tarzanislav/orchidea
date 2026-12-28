// SPDX-License-Identifier: Apache-2.0
/** Dátový model programu. Časy sú v milisekundách od roku 1970 (UTC). */

export type Druh =
  | 'film' | 'serial' | 'sport' | 'dokument'
  | 'deti' | 'spravy' | 'zabava' | 'kultura';

/** 1 = Slovensko a Česko, 2 = Poľsko a Maďarsko, 3 = vybrané zahraničné, 4 = ostatné */
export type Poradie = 1 | 2 | 3 | 4;

export interface Stanica {
  id: string;
  nazov: string;
  krajina?: string;
  poradie: Poradie;
  /** trvalé označenie z katalógu `stanice.json`; chýba, keď stanicu nepoznáme */
  idStanice?: string;
  /** Vymyslená stanica z ukážky. */
  ukazka?: boolean;
}

export interface Relacia {
  id: string;
  stanica: string;
  od: number;
  do: number;
  nazov: string;
  povodny?: string;
  podnazov?: string;
  rok?: number;
  druh: Druh;
  zanre: string[];
  opis?: string;
  ludia?: string[];
  /** krajiny výroby, prvá je hlavná: SK, CZ, CS (Československo), US… */
  krajiny?: string[];
  /** 0 až 10 */
  hodnotenie?: number;
  /** Dĺžka samotného filmu bez reklám, v minútach. */
  dlzkaFilmu?: number;
  seria?: number;
  cast?: number;
  premiera?: boolean;
  nazivo?: boolean;
  titulky?: boolean;
  audiokomentar?: boolean;
  /** napríklad movie/603 alebo tv/1396 */
  tmdb?: string;
  /** napríklad tt0133093 */
  imdb?: string;
  /** stránka relácie u samotnej stanice */
  odkaz?: string;
}

export interface Program {
  stanice: Stanica[];
  relacie: Relacia[];
}

/** Titul z ľubovoľnej databázy alebo zoznamu diváka. */
export interface Titul {
  druh: 'movie' | 'show';
  /** číslo v databáze, z ktorej pochádza; 0 = neznáme */
  cislo: number;
  nazov: string;
  povodny: string;
  rok?: number;
  tmdb?: number;
  imdb?: string;
  hodnotenie?: number;
  /** dĺžka v minútach */
  dlzka?: number;
  opis?: string;
}
