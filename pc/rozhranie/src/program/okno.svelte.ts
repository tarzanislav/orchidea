import type { Okno } from '../komponenty/kostra'
/* Okno Windows nemá vlastný rám: presúvanie a tlačidlá obsluhuje horný pás cez príkaz `okno`. */
const tauri = (window as unknown as { __TAURI__?: { core: { invoke: (m: string, v: unknown) => Promise<unknown> } } }).__TAURI__
let jeCele = $state(false)
/* Zväčšené okno zakrýva celú plochu obrazovky okrem lišty Windows; netreba sa na to pýtať okna. */
const zisti = () => (jeCele = window.outerWidth >= screen.availWidth && window.outerHeight >= screen.availHeight)
const povedz = (co: 'tahaj' | 'mensie' | 'cele' | 'zavri') => () => { void tauri!.core.invoke('okno', { urob: co }) }
if (tauri) { zisti(); window.addEventListener('resize', zisti) }
export const okno: Okno | undefined = tauri && { tahaj: povedz('tahaj'), mensie: povedz('mensie'), cele: povedz('cele'), zavri: povedz('zavri'), get jeCele() { return jeCele } }
