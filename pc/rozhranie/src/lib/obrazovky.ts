import { app, chod, fronta, hladaj, hraj, hrajAlbum, hrajDiel, hrajRadio, hrajStanicu, hrajTitul, hrajVlastne, otvor, pohyb, type Stranka } from './stav.svelte'
import { VIDEA, webStranka } from '../navrh/otvorit.svelte'
import { NALEZY } from '../navrh/pocitac.svelte'
import { VEREJNE } from './tematicke'
import { albumy, radia, stanice, titul } from './udaje'
/** Obrazovky klikacieho návrhu v poradí, v akom sa schvaľujú. V skutočnom programe tento súbor nie je. */
export interface Obrazovka { cast: string; nazov: string; co: string; ukaz: () => void }
function cisto(s: Stranka, x: Partial<typeof app> = {}) {
  Object.assign(app, { hra: null, velky: false, detail: null, album: null, hladanie: false, okienko: true, bocne: '', video: 'hra', hladane: '', zobrazenie: 'stlpce', skupinaProgramu: 'Môj program', zoznam: null, robim: '', tematicke: [...VEREJNE], vypnuteZoznamy: [], radVidno: false, adresa: null, tahaSa: false, otvara: false, nahodneVidea: false, hlasitost: 72, vyrovnat: false, orezat: false, kontrola: { bezi: false, nalezy: [], zavrete: [] }, interpret: null, zoznamS: null, skupina: 'Všetky', kategoria: { film: 'Všetky', serial: 'Všetky' }, ucty: { iptv: true, kinovna: true, hudba: true }, ...x })
  app.posledne = {}
  app.ano.vizualizer = false
  chod(s)
}
/** Skok na obrazovku návrhu je okamžitý, aby sa jej časti nastavili naraz. */
export function ukaz(o: Obrazovka) { pohyb.zapnuty = false; o.ukaz(); pohyb.zapnuty = true }
const al = (id: string) => albumy.find((a) => a.id === id)!
const st = (id: string) => stanice.find((s) => s.id === id)!
export const obrazovky: Obrazovka[] = [
  { cast: 'Televízia', nazov: 'Pripojenie IPTV', co: 'Štyri spôsoby pripojenia. Je to len ukážka, nepíš sem skutočné údaje.', ukaz: () => cisto('ucet', { ucty: { iptv: false, kinovna: false, hudba: true } }) },
  { cast: 'Televízia', nazov: 'Živá TV, mriežka', co: 'Predvolené zobrazenie. Stanica hrá vpravo a popri nej sa dá vyberať ďalej, posuvník hore mení veľkosť okienok.', ukaz: () => { cisto('ziva', { pohlad: 'mriezka' }); hrajStanicu(st('orbis'), false) } },
  { cast: 'Televízia', nazov: 'Živá TV, zoznam', co: 'Jeden klik ukáže program stanice, dvojklik ju prehrá na celé okno. Prehrať ju pustí vpravo v malom.', ukaz: () => cisto('ziva', { pohlad: 'zoznam' }) },
  { cast: 'Televízia', nazov: 'Filmy z IPTV', co: 'Vľavo kategórie od poskytovateľa s počtami, hore rozpozerané, vpravo zoradenie.', ukaz: () => cisto('tvfilmy') },
  { cast: 'Televízia', nazov: 'Detail filmu', co: 'Verziu, zvuk a titulky vyberá program sám, dajú sa zmeniť ešte pred prehraním.', ukaz: () => { cisto('tvfilmy'); otvor(titul('majak')) } },
  { cast: 'Televízia', nazov: 'Detail seriálu', co: 'Série, diely s opisom, pozreté a stiahnutie pri každom dieli.', ukaz: () => { cisto('tvserialy'); otvor(titul('tichy')) } },
  { cast: 'Prehrávač', nazov: 'Film, zvuk a titulky', co: 'K českému a slovenskému zvuku sú titulky vypnuté, tu sú zapnuté ručne. Kolieskom myši sa mení hlasitosť.', ukaz: () => { cisto('tvfilmy'); hrajTitul(titul('majak')); app.bocne = 'stopy'; app.titulky = 2 } },
  { cast: 'Prehrávač', nazov: 'Živá stanica a zoznam staníc', co: 'Stanice sa prepínajú bez odchodu z obrazu. Reláciu možno posunúť späť na začiatok.', ukaz: () => { cisto('ziva'); hrajStanicu(st('orbis')); app.bocne = 'zoznam' } },
  { cast: 'Prehrávač', nazov: 'Koniec dielu', co: 'Ďalší diel sa pustí sám po desiatich sekundách, dá sa zastaviť.', ukaz: () => { cisto('serialy'); hrajDiel(titul('linka'), 2, 3, 0.975) } },
  { cast: 'Prehrávač', nazov: 'Stanica neodpovedá', co: 'Porucha povie, čo sa stalo, a ponúkne, čo ďalej.', ukaz: () => { cisto('ziva'); hrajStanicu(st('arena')); app.video = 'chyba' } },
  { cast: 'Prehrávač', nazov: 'Malý obraz v rohu', co: 'Film hrá ďalej aj pri prezeraní iných častí programu.', ukaz: () => { cisto('program'); hraj({ druh: 'video', nazov: 'Hlas z orbity', pod: '2025 · 1 h 47 min', titul: titul('orbita') }, false, 0.3) } },
  { cast: 'Domov', nazov: 'Domov', co: 'Pokračovanie, televízia, novinky, tematické zoznamy a hudba. Usporiadať zmení poradie riadkov.', ukaz: () => cisto('domov') },
  { cast: 'Domov', nazov: 'Domov pri prvom spustení', co: 'Kým nie je nič pripojené, Domov ponúkne tri cesty.', ukaz: () => cisto('domov', { ucty: { iptv: false, kinovna: false, hudba: false } }) },
  { cast: 'Kinovna', nazov: 'Pripojenie Kinovny', co: 'Najprv kódom, druhá možnosť je meno a heslo. Je to len ukážka, nepíš sem skutočné údaje.', ukaz: () => cisto('prehlad', { ucty: { iptv: true, kinovna: false, hudba: true } }) },
  { cast: 'Kinovna', nazov: 'Prehľad', co: 'Pokračovanie, ďalšie diely, novinky a tematické zoznamy. Usporiadať mení riadky.', ukaz: () => cisto('prehlad') },
  { cast: 'Kinovna', nazov: 'Filmy a filtre', co: 'V každom filtri sa dá vybrať viac hodnôt a celý výber uložiť do Moje filtre.', ukaz: () => cisto('filmy') },
  { cast: 'Kinovna', nazov: 'Náhodný výber', co: 'Rovnaké filtre, počet návrhov 1 až 20 a tlačidlo Ďalšie návrhy.', ukaz: () => cisto('nahodny') },
  { cast: 'Kinovna', nazov: 'Moje zoznamy', co: 'Vlastné zoznamy sú rovnaké na počítači aj na krabičke.', ukaz: () => cisto('zoznamy') },
  { cast: 'Pribudlo', nazov: 'Hľadanie v televízii', co: 'Jedno pole vľavo hore nájde stanice, filmy aj seriály. Pole v hornej lište hľadá navyše v Kinovni a v hudbe.', ukaz: () => { cisto('ziva'); hladaj('sta') } },
  { cast: 'Pribudlo', nazov: 'TV program, Stĺpce', co: 'Otvára sa Mojím programom, hore sú len dva riadky. Zapni Na stiahnutie alebo Na zhliadnutie, poklikaj relácie a potvrď ich naraz hore.', ukaz: () => cisto('program') },
  { cast: 'Pribudlo', nazov: 'TV program, Témy', co: 'Ponuka podľa toho, o čo ide. Rovnaký titul je v téme raz. Označuje sa rovnako ako v stĺpcoch.', ukaz: () => cisto('program', { zobrazenie: 'temy', skupinaProgramu: 'Všetky' }) },
  { cast: 'Pribudlo', nazov: 'TV program, Zoznam', co: 'Všetko natesno podľa času. Aj tu sa dajú relácie označiť a potvrdiť naraz.', ukaz: () => cisto('program', { zobrazenie: 'zoznam', skupinaProgramu: 'Všetky' }) },
  { cast: 'Pribudlo', nazov: 'Zostaviť Môj program', co: 'Klikom pridáš, ťahaním zmeníš poradie. Hviezdička v Živej TV mení ten istý zoznam.', ukaz: () => cisto('mojprogram') },
  { cast: 'Pribudlo', nazov: 'Na zhliadnutie', co: 'Odvysielané relácie sa prehrajú z archívu, na budúce program upozorní.', ukaz: () => cisto('tvpozriet', { pozriet: [{ stanica: 'orbis', od: 1140 }, { stanica: 'luna', od: 1235 }, { stanica: 'dunaj', od: 1275 }] }) },
  { cast: 'Pribudlo', nazov: 'Nastavenia, Čo zobraziť', co: 'Vypínače na jednom mieste. Skús vypnúť LÝRU alebo Plagáty a pozri sa inam.', ukaz: () => { cisto('nastavenia'); setTimeout(() => document.querySelector<HTMLElement>('[data-cast=zobrazit]')?.click(), 80) } },
  { cast: 'Pribudlo', nazov: 'Tematický zoznam', co: 'Sezónne zoznamy sa v ponuke objavia a zmiznú podľa dátumu, Zlatý fond a Rozprávky sú tam vždy. Pravé tlačidlo alebo tri bodky ponúknu Vypnúť.', ukaz: () => { cisto('prehlad'); chod('tematicky', { tematicky: 'vianoce-czsk' }) } },
  { cast: 'Pribudlo', nazov: 'Urobiť tematický zoznam', co: 'Zo zoznamu v Mojich zoznamoch: nadpis, kedy sa ukazuje a pre koho. Voľbu Pre všetkých vidí len vlastník.', ukaz: () => { cisto('zoznamy'); Object.assign(app, { zoznam: 'S deťmi', robim: 'udaje' }) } },
  { cast: 'LÝRA', nazov: 'LÝRA pri prvom otvorení', co: 'Bez hudby v počítači ponúkne výber priečinka a rádiá, ktoré hrajú hneď.', ukaz: () => cisto('hudba', { ucty: { iptv: true, kinovna: true, hudba: false } }) },
  { cast: 'LÝRA', nazov: 'Albumy', co: 'Klik otvorí album, kruh ho hneď prehrá. Pravé tlačidlo ukáže ostatné možnosti.', ukaz: () => cisto('hudba') },
  { cast: 'LÝRA', nazov: 'Album a rad skladieb', co: 'Dole je tlačidlo Rad skladieb. Poradie sa mení ťahaním, Náhodné poradie zamieša to, čo ešte nehralo.', ukaz: () => { cisto('hudba', { album: al('polnoc') }); chod('hudba', { album: al('polnoc') }); hrajAlbum(al('polnoc'), 2); app.pozicia = 0.32; app.radVidno = true } },
  { cast: 'LÝRA', nazov: 'Interpret', co: 'Všetky albumy a skladby jedného interpreta.', ukaz: () => { cisto('interpreti'); chod('interpreti', { interpret: 'Hana Brezová' }) } },
  { cast: 'LÝRA', nazov: 'Skladby', co: 'Klik na názov stĺpca zoradí. Klik na riadok prehrá skladbu a ďalšie pôjdu v poradí, v akom ich vidíš.', ukaz: () => cisto('skladby') },
  { cast: 'LÝRA', nazov: 'Rádiá', co: 'Slovenské a české prvé, potom zo sveta. Témy, bez reklám, vlastné rádio cez adresu.', ukaz: () => { cisto('radia'); hrajRadio(radia[6]!) } },
  { cast: 'LÝRA', nazov: 'Zoznamy skladieb', co: 'Zoznam sa plní cez tri bodky pri skladbe alebo sa doň uloží celý rad.', ukaz: () => cisto('zoznamyskladieb') },
  { cast: 'LÝRA', nazov: 'Prehrávač hudby', co: 'Vpravo Zvuk: vyrovnanie hlasitosti, ladenie 432 Hz a vizualizér. Oba posledné sú na začiatku vypnuté, tu je vizualizér zapnutý na ukážku.', ukaz: () => { cisto('hudba'); fronta.nahodne = false; hrajAlbum(al('kvety'), 1); Object.assign(app, { velky: true, pozicia: 0.4, bocne: 'nastavenia' }); app.ano.vizualizer = true } },
  { cast: 'LÝRA', nazov: 'Hľadanie v LÝRE', co: 'Interpreti, albumy, skladby a rádiá s počtami, rovnako ako v televízii a Kinovni.', ukaz: () => { cisto('hudba'); hladaj('no') } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Otvoriť vlastné video', co: 'Tlačidlo je na Domove, v hornom páse aj v prehrávači. Ctrl+O otvorí súbor hneď.', ukaz: () => { cisto('domov'); app.otvara = true } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Otvoriť adresu', co: 'Jedno pole. Skopírovanú adresu stačí vložiť kdekoľvek cez Ctrl+V a rovno sa skúsi prehrať. Tu je webová stránka, preto chyba.', ukaz: () => { cisto('domov'); app.adresa = { text: 'https://priklad.sk/film/zatmenie', skusa: false, chyba: '' }; otvorHned() } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Pretiahnutie do okna', co: 'Takto vyzerá okno, kým nad ním niečo ťaháš. Skús to s vlastným súborom, nič sa nikam neposiela.', ukaz: () => { cisto('ziva'); app.tahaSa = true } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Priečinok v prehrávači', co: 'Videá idú za sebou podľa názvu, N a P prepínajú. Program pokračuje tam, kde si skončil, a chvíľu ponúka Od začiatku.', ukaz: () => { cisto('domov'); hrajVlastne('Dovolenka pri mori', VIDEA, 2); app.bocne = 'zoznam' } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Hlasitosť do 200 %', co: 'Vľavo dole. Za značkou sa zvuk zosilňuje a posuvník zmení farbu. Koliesko myši sa na 100 % zastaví, ďalej ide až po chvíľke.', ukaz: () => { cisto('tvfilmy'); hrajTitul(titul('majak')); app.hlasitost = 140 } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Vyrovnať hlasitosť a kam ide zvuk', co: 'V paneli Zvuk a titulky pod titulkami. Kam ide zvuk sa ukáže, len keď je z čoho vyberať.', ukaz: () => { cisto('tvfilmy'); hrajTitul(titul('majak')); app.bocne = 'stopy'; setTimeout(() => document.querySelector('.film .panel')?.scrollTo(0, 9999), 80) } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Obraz: orezať čierne pruhy', co: 'Prepínač pod tvarom obrazu. Predvolene je vypnutý a program si voľbu pamätá.', ukaz: () => { cisto('tvfilmy'); hrajTitul(titul('majak')); app.bocne = 'nastavenia' } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Upozornenie: chýba ovládač', co: 'Ukáže sa, len keď niečo naozaj kazí prehrávanie. Po zavretí sa na tú istú vec už neozve.', ukaz: () => cisto('domov', { kontrola: { bezi: false, nalezy: [NALEZY[0]!], zavrete: [] } }) },
  { cast: 'Na schválenie 30. 12.', nazov: 'Nastavenia, Kontrola počítača', co: 'Všetky nálezy na jednom mieste a tlačidlo Skontrolovať znova.', ukaz: () => { cisto('nastavenia', { kontrola: { bezi: false, nalezy: [...NALEZY], zavrete: NALEZY.map((x) => x.id) } }); setTimeout(() => document.querySelector<HTMLElement>('[data-cast=pocitac]')?.click(), 80) } },
  { cast: 'Na schválenie 30. 12.', nazov: 'Nastavenia, film v HDR', co: 'Nový prepínač na konci časti Prehrávanie, predvolene vypnutý.', ukaz: () => { cisto('nastavenia'); setTimeout(() => document.querySelector<HTMLElement>('[data-cast=prehravanie]')?.click(), 80) } },
]
const otvorHned = () => { const t = app.adresa!.text; app.adresa!.chyba = webStranka(t) }
