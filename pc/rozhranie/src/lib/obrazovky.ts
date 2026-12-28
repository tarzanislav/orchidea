import { app, chod, hladaj, hraj, hrajDiel, hrajStanicu, hrajTitul, otvor, pohyb, type Stranka } from './stav.svelte'
import { VEREJNE } from './tematicke'
import { stanice, titul } from './udaje'
/** Obrazovky klikacieho návrhu v poradí, v akom sa schvaľujú. V skutočnom programe tento súbor nie je. */
export interface Obrazovka { cast: string; nazov: string; co: string; ukaz: () => void }
function cisto(s: Stranka, x: Partial<typeof app> = {}) {
  Object.assign(app, { hra: null, velky: false, detail: null, album: null, hladanie: false, okienko: true, bocne: '', video: 'hra', hladane: '', zobrazenie: 'stlpce', skupinaProgramu: 'Môj program', zoznam: null, robim: '', tematicke: [...VEREJNE], vypnuteZoznamy: [], skupina: 'Všetky', kategoria: { film: 'Všetky', serial: 'Všetky' }, ucty: { iptv: true, kinovna: true }, ...x })
  app.posledne = {}
  chod(s)
}
/** Skok na obrazovku návrhu je okamžitý, aby sa jej časti nastavili naraz. */
export function ukaz(o: Obrazovka) { pohyb.zapnuty = false; o.ukaz(); pohyb.zapnuty = true }
const st = (id: string) => stanice.find((s) => s.id === id)!
export const obrazovky: Obrazovka[] = [
  { cast: 'Televízia', nazov: 'Pripojenie IPTV', co: 'Štyri spôsoby pripojenia. Je to len ukážka, nepíš sem skutočné údaje.', ukaz: () => cisto('ucet', { ucty: { iptv: false, kinovna: false } }) },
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
  { cast: 'Domov', nazov: 'Domov pri prvom spustení', co: 'Kým nie je nič pripojené, Domov ponúkne tri cesty.', ukaz: () => cisto('domov', { ucty: { iptv: false, kinovna: false } }) },
  { cast: 'Kinovna', nazov: 'Pripojenie Kinovny', co: 'Najprv kódom, druhá možnosť je meno a heslo. Je to len ukážka, nepíš sem skutočné údaje.', ukaz: () => cisto('prehlad', { ucty: { iptv: true, kinovna: false } }) },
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
]
