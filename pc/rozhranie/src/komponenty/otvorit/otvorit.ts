import type { MenoIkony } from '../Ikona.svelte'
/** Tri cesty k vlastnému videu. Rovnaké sú na Domove, v hornom páse aj v prehrávači. */
export interface OtvoritAkcie { subor: () => void; priecinok: () => void; adresa: () => void }
export const CESTY: { id: keyof OtvoritAkcie; ikona: MenoIkony; text: string; pod: string; klaves?: string }[] = [
  { id: 'subor', ikona: 'film', text: 'Súbor', pod: 'Jedno alebo viac videí', klaves: 'Ctrl O' },
  { id: 'priecinok', ikona: 'priecinok', text: 'Priečinok', pod: 'Videá pôjdu za sebou' },
  { id: 'adresa', ikona: 'svet', text: 'Adresa', pod: 'Odkaz na video alebo rádio', klaves: 'Ctrl V' },
]
/** Text zo schránky alebo pretiahnutý z prehliadača, ak je to jediná webová adresa. */
export function jeAdresa(t: string): string | null {
  const x = t.trim()
  return /^https?:\/\/[^\s/]+\S*$/i.test(x) ? x : null
}
