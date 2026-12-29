/** Zmena obrazovky ako jeden plynulý pohyb: čo má v oboch stavoch rovnaké meno (obraz, plagat), preletí na nové miesto. */
export function plynule(zmen: () => Promise<void>, zapnute = true) {
  if (!zapnute || !document.startViewTransition || matchMedia('(prefers-reduced-motion: reduce)').matches) return void zmen()
  document.startViewTransition(zmen).ready.catch(() => {})
}
