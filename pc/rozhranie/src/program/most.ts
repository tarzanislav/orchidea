/** Spojenie s programom: príkazy a udalosti vo formáte JSON. V okne cez Tauri, pri vývoji cez miestny server
 *  (`rozhranie_server`). Heslá a kľúče idú len smerom do programu, späť nikdy. */
interface Tauri { core: { invoke<T>(prikaz: string, v?: Record<string, unknown>): Promise<T> } }
const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__

export interface Stav { teraz: number; pasmo_min: number; ucet: boolean; server: string; prihlasit: boolean; overuje: boolean; stanice: boolean; v_rade: number; navrh: number; verzia: string; moje_stanice: string; stranky: number; stranky_nejdu: boolean; stlmit_pozrete: boolean
  /** koľko relácií je v Na zhliadnutie */ zhliadnutie: number
  /** Server neodpovedá; program sa sám pripája znova. */ bez_spojenia: boolean
  /** Prehrávač: po konci dielu pustiť ďalší. */ dalsi_sam: boolean
  /** Prehrávač: veľkosť titulkov, 70 až 160 %. */ titulky_velkost: number
  /** Účet má filmy alebo seriály a most ich vie; bez toho sa ich karty neukážu. */
  vod?: boolean; /** Kinovna je pripojená */ kinovna?: boolean; /** testovací režim: všetko je vymyslené */ testovaci?: boolean }
export interface Stanica { kluc: string; meno: string; cislo: number; archiv: number; kategoria: string | null; logo: boolean; oblubena: boolean; poradie: number | null }
export interface Usek { od: number; do: number; nazov: string }
export interface PraveBezi { teraz: number; stanice: { kluc: string; nacitava: boolean; teraz: Usek | null; dalej: Usek | null }[] }
/** Relácia z Na zhliadnutie; `archiv` = stanica ju má alebo bude mať v archíve, `bolo` = už sa nedá získať */
export interface PozrietRelacia { stanica: string; nazov_stanice: string | null; od: number; do: number; nazov: string; podnazov: string | null; rok: number | null; kedy: 'bude' | 'bezi' | 'archiv' | 'bolo'; archiv: boolean; kinovna: VKinovni }
export interface Kategoria { id: string; meno: string }
export interface Relacia { od: number; do: number; nazov: string; podnazov: string | null; opis: string | null; rok: number | null; druh: string | null; stav: 'stiahnut' | 'uloha' | 'oznacena' | 'buduca' | 'nedostupna' | 'program'; popis: string | null; podiel: number | null; kinovna: VKinovni
  /** z tohto počítača, z Večernice a z iných počítačov (`stiahnute_inde` = len na inom); `rozpozerane` je podiel 0 až 1 */
  stiahnute: boolean; stiahnute_inde: boolean; pozrete: boolean; chcem: boolean; rozpozerane: number | null
  /** podľa Večernice: témy, `film`, `serial` alebo `ine`, krajiny výroby, hodnotenie 0 až 10, odhad reklám v minútach */
  temy: string[]; forma: string; krajiny: string[]; hodnotenie: number | null; reklamy: number | null
  /** je v Na zhliadnutie */ zhliadnut: boolean }
/** Odporúčaná relácia; bez `kluc` stanicu v programe nemáme. `den` je voči dnešku. */
export interface Odporucana { kluc: string | null; stanica: string | null; den: number; preco: string | null; chod: string | null; relacia: Relacia }
export interface Zostava { id: 'plagaty' | 'jedalnicek' | 'tyzden'; relacie: Odporucana[] }
/** Film alebo seriál, ktorý už je v Kinovni. O jednotlivom diele zoznam titulov nevie. */
export type VKinovni = 'film' | 'serial' | null
export interface ProgramStanice { kluc: string; chyba: boolean; relacie: Relacia[] | null }
export interface Program { dnes: number; den: number; teraz: number; stanice: ProgramStanice[] }
export interface Stopa { id: number; druh: 'obraz' | 'zvuk' | 'titulky' | 'ine'; meno: string; podrobnosti: string; zapisatelna: boolean; dovod: string | null; oznacena: boolean
  /** „vzdy“ = na tejto stanici sa vynecháva vždy, „opis“ = zvukový opis podľa Nastavení, „da“ = dá sa tak nastaviť */
  vynechat: 'vzdy' | 'opis' | 'da' | null }
export interface Co { nazov: string; stanica: string | null; od: number | null; dlzka_s: number | null }
export interface Polozka { kluc: string; polozka: Co; stav: 'zistuje' | 'hotovo' | 'chyba' | 'odlozene'; sprava: string | null; stopy: Stopa[]; kinovna: VKinovni; karta: KartaTitulu }
/** Čo o titule vie TMDB, program staníc alebo zoznam filmov; `plagat` = obrázok dá príkaz `karty_obrazky`. */
export interface KartaTitulu { rok: number | null; zanre: string[]; krajiny: string[]; minut: number | null; hodnotenie: number | null; popis: string | null; plagat: boolean }
export interface Uloha { id: number; polozka: Co; stav: 'caka' | 'bezi' | 'pozastavena' | 'hotova' | 'chyba'; chyba: string | null; podiel: number | null; bajtov: number; bajtov_s: number; subor: string | null; trvanie_s: number | null; zvuk: string[] | null; titulky: string[] | null; stopy: Stopa[] }
/** Súbor v záložke Stiahnuté; časy `od`, `kedy` v sekundách. */
export interface StiahnutySubor {
  id: number; nazov: string; stanica: string | null; od: number | null; kedy: number; trvanie_ms: number; /** null = súbor na mieste nie je */ bajtov: number | null; orezany: boolean
  /** `hotovo` = orezaný súbor čaká na „Je to dobré“ alebo „Orezať inak“ */ strih: 'nic' | 'reze' | 'hotovo' | 'chyba'; podiel: number | null; chyba: string | null; /** čo sa pri sťahovaní nepodarilo */ poznamka: string | null; novy_ms: number | null
}
/** Odpoveď na `strih` s `urob: 'udaje'`; ďalšie úkony: orez, zrus, dobre, inak, odober, ukaz. */
export interface UdajeStrihu { trvanie_ms: number; snimka_ms: number; /** strihá sa presne na snímku */ presne: boolean; od_ms: number; do_ms: number }
export interface Stahovanie { ulohy: Uloha[]; navrh: Polozka[]; cakajuce: Cakajuca[]; nedostupne: Nedostupna[]; priecinok: string; /** sťahovanie stojí, lebo sa z toho istého účtu pozerá */ caka_na_prehravac: boolean }
/** Označená relácia, ktorá sa ešte nevysielala; po odvysielaní príde do frontu sama. */
export interface Cakajuca { kluc: string; nazov: string; stanica: string | null; od: number; dlzka_s: number }
/** Relácia z Večernice, ktorá sa nedá stiahnuť, a prečo. */
export interface Nedostupna { kluc: string; nazov: string; stanica: string | null; od: number; dovod: string }
export interface Nastavenia { priecinok: string; predstih_min: number; presah_min: number; jazyky: string; len_moje_zvuk: boolean; len_moje_titulky: boolean; zvukovy_opis: boolean; vynechane: { stanica: string; stopa: string }[]; tempo: number; kapitoly: boolean; nazvoslovie: number; tmdb: boolean; histra: boolean; histra_stav: string; kinovna: Kinovna; kinovna_filmy: boolean; kinovna_serialy: boolean; odporucania: boolean; stlmit_pozrete: boolean; dalsi_sam: boolean; titulky_velkost: number; /** kedy sa titulky zapnú samy: keď treba, vždy, nikdy */ titulky_kedy: 'auto' | 'vzdy' | 'nikdy'; /** film v HDR na obrazovku so zapnutým HDR bez prevodu; predvolene nie */ hdr_obrazovka: boolean; vymena: Vymena | null }
/** Synchronizácia s inými počítačmi; `kedy` je posledné úspešné zosúladenie. Bez nej (`null`) sa neponúka. */
export interface Vymena { stav: 'vypnuta' | 'pripaja' | 'hotova' | 'odmietnuta' | 'caka' | 'plna' | 'neznama' | 'zrusena'; kedy: number | null; ponuka: string | null }
/** `caka` = na serveri treba potvrdiť `kod`; `chyba` = pripojenie sa nepodarilo alebo kód prepadol, prečo hovorí `sprava`; `server` je meno bez cesty */
export interface Kinovna { stav: 'nepripojene' | 'caka' | 'pripojene' | 'chyba'; server: string | null; sparovana: boolean; kod: string | null; plati_min: number | null; plati_s: number | null; sprava: string | null; nacitava: boolean; filmov: number; serialov: number; /** koľko požiadaviek dnes odišlo na server */ poziadavky: Record<'zoznam' | 'podrobnosti' | 'obrazky' | 'prehravanie' | 'ostatne' | 'odmietnute', number> & { /** hlásenia, kde sa vo filme je */ miesto?: number } }

/* ---- Filmy a seriály z IPTV (vod_*). Kľúč je nepriehľadný text; adresy, mená ani heslá v ňom nie sú. ---- */
export type DruhVod = 'film' | 'serial'
/** `front` = čaká v Na stiahnutie, `uloha` = už sa sťahuje; `popis` je text k úlohe ako pri relácii */
export type StavVod = 'nic' | 'front' | 'uloha'
export interface VodKategorie { nacitava: boolean; vsetky: number; kategorie: { id: string; meno: string; pocet: number | null }[]; oblubene: number; chcem: number; rozpozerane: number }
export interface VodTitul { kluc: string; druh: DruhVod; nazov: string; rok: number | null; zaner: string | null; hodnotenie: number | null; plagat: boolean; stav: StavVod; popis: string | null; podiel: number | null; stiahnute: boolean; pozrete: boolean; oblubene: boolean; chcem: boolean; rozpozerane: number | null; kinovna: VKinovni }
/** `pismena`: začiatočné písmeno a miesto, kde začína; len pri zoradení podľa názvu a len s prvou stranou. */
export interface VodZoznam { nacitava: boolean; celkom: number; polozky: VodTitul[]; pismena?: [string, number][] }
export interface VodDiel { kluc: string; cislo: number; nazov: string | null; dlzka_s: number | null; opis: string | null; obrazok: boolean; stav: StavVod; popis: string | null; podiel: number | null; stiahnute: boolean; pozrete: boolean; rozpozerane: number | null }
/** Kým podrobnosti nie sú, príde len `nacitava` a po načítaní udalosť. */
export type VodDetail = { nacitava: true } | (VodPodrobne & { nacitava: false })
export interface VodPozadie { nacitava: boolean; obrazok: string | null }
/** `serie` má len seriál; `kluc` série slúži na stiahnutie celej naraz */
export interface VodPodrobne extends VodTitul { povodny: string | null; opis: string | null; dlzka_s: number | null; krajina: string | null; rezia: string | null; herci: string[]; pozadie: boolean; serie: { kluc: string; cislo: number; diely: VodDiel[] }[] }

/* ---- Karta Kinovny (`kn_*`): tvar filmov z IPTV a čo server vie navyše. Kľúče jednej karty v druhej neplatia. ----
 * Knižnica je celá v počítači, kn_zoznam, kn_kategorie a kn_nahodne sa servera nepýtajú; kn_detail volať až po otvorení titulu. */
/** `diel` a `seria` len v prehľade a zoznamoch diváka: `nazov` je vtedy seriál, `podnazov` séria, číslo a názov dielu, `serial` kľúč seriálu */
export interface KnTitul extends Omit<VodTitul, 'druh'> { druh: DruhVod | 'diel' | 'seria'; podnazov: string | null; serial: string | null; seria: number | null; diel: number | null; /** 4K, HDR… */ kvalita: string[]; /** obrázok na šírku */ siroky: boolean; /** účet ho prehrať nesmie */ zamknute: boolean; zostava_min: number | null; /** seriál: koľko dielov ostáva */ nepozretych: number | null }
/** Príkaz `kn_plagaty`: všetko, čo je práve vidieť; odpoveď je `{ kluc: dataURL }`. */
export interface KnPlagatyDopyt { kluce: string[]; tvar?: 'plagat' | 'siroky'; /** ktoré z `kluce` už stránka má; tie sa neposielajú znova */ mam?: string[] }
export interface KnZoznam { nacitava: boolean; celkom: number; filmov?: number; serialov?: number; polozky: KnTitul[]; pismena?: [string, number][] }
export interface KnMoznost { id: string; pocet: number }
/** Z čoho sa dá vo filtroch vyberať, od najčastejšieho; `null` = server to v zozname neuvádza, filter neukázať */
export interface KnMoznosti { zanre: KnMoznost[] | null; kvalita: KnMoznost[] | null; krajiny: KnMoznost[] | null; jazyky: KnMoznost[] | null; zvuk: null; titulky: null; roky: [number, number] | null }
/** `kategorie` sú žánre */
export interface KnKategorie extends VodKategorie { pozrete: number; moznosti: KnMoznosti }
/** V jednom filtri platí „alebo“, medzi filtrami „a zároveň“. */
export interface KnFiltre { zanre?: string[]; kvalita?: string[]; krajiny?: string[]; /** pôvodný jazyk */ jazyky?: string[]; od_roku?: number; do_roku?: number; nevidene?: boolean }
export interface KnDiel extends VodDiel { zostava_min: number | null; /** súbor na serveri je */ dostupny: boolean }
/** Kým je `nacitane` nepravda, sú `diely` prázdne; vypýta ich `kn_seria` s kľúčom série. */
export interface KnSeria { kluc: string; cislo: number; nazov: string; nepozretych: number | null; nacitane: boolean; diely: KnDiel[] }
export interface KnZvuk { id: number; jazyk: string | null; meno: string; podrobnosti: string; /** server ho musí previesť */ prevod: boolean }
/** `id` verzie a zvuku idú do `co` prehrávača */
export interface KnVerzia { id: string; nazov: string; kvalita: string; subor: string | null; bajtov: number | null; dlzka_s: number | null; predvolena: boolean; dostupna: boolean; zvuk: KnZvuk[]; titulky: { jazyk: string | null; meno: string; podrobnosti: string }[] }
/** `pokracovat` je kľúč dielu, ktorým sa pokračuje, `seria` číslo série, ktorú ukázať prvú; `zoznamy` sú `id` zoznamov, v ktorých titul je */
export interface KnPodrobne extends KnTitul { povodny: string | null; opis: string | null; zanre: string[]; dlzka_s: number | null; vek: string | null; krajina: string | null; rezia: string | null; scenar: string | null; hudba: string | null; kamera: string | null; herci: string[]; obsadenie: { meno: string; postava: string | null }[]; pozadie: boolean; verzie: KnVerzia[]; zoznamy: string[]; podobne: KnTitul[]; serie: KnSeria[]; pokracovat?: string | null }
/** Kým podrobnosti nie sú, príde to, čo o titule povedal zoznam. */
export type KnDetail = { nacitava: true; titul: KnTitul | null } | (KnPodrobne & { nacitava: false })
export interface KnPrehlad { nacitava: boolean; chyba: string | null; pokracovat: KnTitul[]; dalsie: KnTitul[]; filmy: KnTitul[]; serialy: KnTitul[]; chcem: KnTitul[] }
export interface KnMojZoznam { id: string; druh: 'oblubene' | 'chcem' | 'vlastny'; nazov: string; pocet: number | null; vlastny: boolean; smie_upravit: boolean; majitel: string | null; zdielany: boolean }

/* ---- Prehrávač (`prehravac`): príkazy a význam polí opisuje pc/prehravanie/ROZHRANIE.md, časti 2 až 4. ---- */
/** Čo prehrať; adresa v ňom nikdy nie je. `od` a `do` sú v sekundách UTC. */
export type CoPrehrat = { druh: 'stanica' | 'film' | 'diel'; kluc: string } | { druh: 'kn_film' | 'kn_diel'; kluc: string; verzia?: string; zvuk?: number; /** jazyk alebo `nikdy` */ titulky?: string } | { druh: 'relacia'; stanica: string; od: number; do?: number } | { druh: 'stiahnute'; id: number } | { druh: 'subor'; id: number; novy?: boolean; /** v editore: miesto ani pozreté sa nezapamätá */ strih?: boolean }
export interface StopaPrehravaca { id: number; druh: 'zvuk' | 'titulky'; meno: string; podrobnosti: string; oznacena: boolean; posun_ms: number; vynutene?: boolean }
export interface UsekDiela { od_ms: number; do_ms: number }
export interface TitulokPrehravaca { od_ms: number; do_ms: number; text: string; kurziva: boolean; poloha: 'dole' | 'hore' }
/** Príde po každej zmene, nie pri plynutí času: kým `stav` je `hra`, polohu dopočíta stránka od prijatia. */
export interface StavPrehravaca {
  stav: 'nic' | 'nacitava' | 'hra' | 'pozastavene' | 'skoncene' | 'chyba'; pokus: number; co: CoPrehrat | null; nazov: string; podnazov: string | null
  zivo: boolean; pozadu_ms?: number; poloha_ms: number; /** pri pozastavení začiatok snímky, ktorú vidno */ snimka_od_ms: number | null; trvanie_ms: number | null; posun_od_ms: number | null; posun_do_ms: number | null
  /** kde v zázname z archívu je samotná relácia */ relacia: UsekDiela | null
  stopy: StopaPrehravaca[]; titulky: TitulokPrehravaca[]; /** 0 až 200, nad 100 sa zosilňuje */ hlasitost: number; stlmene: boolean; /** vyrovnaná hlasitosť filmu */ vyrovnanie: boolean; /** bez čiernych pruhov v obraze */ orezanie: boolean; /** `id` vybraného výstupu zvuku, `null` = predvolený */ vystup: string | null; pomer: 'povodny' | 'vyplnit' | '16:9' | '4:3'
  /** aspoň dve, inak prázdne */ kapitoly: { od_ms: number; nazov: string }[]
  /** úsek na preskočenie, keď ho kapitoly súboru pomenujú */ uvod: UsekDiela | null; zaver: UsekDiela | null
  /** diel seriálu pred týmto a po ňom; stanice prepína stránka sama podľa svojho zoznamu */ predosly: { nazov: string } | null; dalsi: { nazov: string } | null
  /** pri `po_dieli` ďalší diel sám nepúšťať ani neodpočítavať */ vypnut_o: { zostava_min: number | null; po_dieli: boolean } | null
  cela_obrazovka: boolean; obraz?: { sirka: number; vyska: number; hdr: boolean }; upozornenie: string | null; chyba?: { text: string; znova: boolean }
}
/** Odpoveď na príkaz `vystupy`. Vybraný výstup, ktorý v zozname nie je, práve nie je pripojený. */
export interface VystupyZvuku { vystupy: { id: string; meno: string; predvoleny: boolean }[] }
let prehravac: (s: StavPrehravaca) => void = () => {}
export const naPrehravac = (f: (s: StavPrehravaca) => void) => (prehravac = f)

/* ---- Kontrola počítača (`kontrola`): pc/prehravanie/ROZHRANIE.md, časť 7. ---- */
/** `upozornit` = ukázať samo; ostatné nálezy patria len do Nastavení. `tlacidlo` a `inak` sú texty tlačidiel. */
export interface NalezPocitaca { id: string; nadpis: string; veta: string; upozornit: boolean; tlacidlo: string | null; inak: string | null }
export interface KontrolaPocitaca { bezi: boolean; nalezy: NalezPocitaca[] }
let kontrola: (k: KontrolaPocitaca) => void = () => {}
export const naKontrolu = (f: (k: KontrolaPocitaca) => void) => (kontrola = f)
/* Esc vždy najprv zruší celú obrazovku, nech je na stránke čokoľvek; až ďalší patrí stránke. */
let celaObrazovka = false
window.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || !celaObrazovka) return
  e.preventDefault()
  e.stopImmediatePropagation()
  void prikaz('prehravac', { urob: 'cela_obrazovka', ano: false })
}, true)

async function posli(cesta: 'most' | 'prehravac' | 'udalost', text: string): Promise<string> {
  if (tauri) return tauri.core.invoke<string>(cesta, cesta === 'udalost' ? undefined : { prikaz: text })
  return (await fetch(`/${cesta === 'udalost' ? cesta : 'most'}`, { method: 'POST', body: text })).text()
}
let oznam: (t: string) => void = () => {}
export const naOznam = (f: (t: string) => void) => (oznam = f)

/** Príkaz programu; chyba je text pre človeka. */
export async function prikaz<T = null>(meno: string, v: Record<string, unknown> = {}): Promise<T> {
  /* Príkazy prehrávača majú vlastnú cestu, na ktorej sa nepredbiehajú; na údaje sa čaká, preto idú spoločnou. */
  const cesta = meno === 'prehravac' && v.urob !== 'udaje' ? 'prehravac' : 'most'
  const o = JSON.parse(await posli(cesta, JSON.stringify({ prikaz: meno, ...v }))) as { ok?: T; chyba?: string; oznam?: string }
  if (o.oznam) oznam(o.oznam)
  if (o.chyba !== undefined) throw new Error(o.chyba)
  return o.ok as T
}
/** Čaká na udalosti; po každej zavolá `zmena`. */
export async function pocuvaj(zmena: () => void) {
  for (;;) {
    try {
      const v = JSON.parse(await posli('udalost', '')) as { oznam?: string | null; prehravac?: StavPrehravaca; kontrola?: KontrolaPocitaca }[]
      for (const u of v) {
        if (u.oznam) oznam(u.oznam)
        if (u.prehravac) {
          celaObrazovka = u.prehravac.cela_obrazovka
          prehravac(u.prehravac)
        }
        if (u.kontrola) kontrola(u.kontrola)
      }
      // stav prehrávača a kontrola sú celé v udalosti, ostatné údaje sa nimi nemenia
      if (v.some((u) => !u.prehravac && !u.kontrola)) zmena()
    } catch {
      await new Promise((r) => setTimeout(r, 1000))
    }
  }
}
