/** Dlhý zoznam rovnako vysokých riadkov: kreslia sa len tie, ktoré vidno, ostatné nahradí prázdne miesto hore a dole. */
export function vidneRiadky(vyska: number, pocet: () => number, sam = false) {
  let hore = $state(0), okno = $state(0), koren: HTMLElement | undefined, plocha: HTMLElement | undefined
  /* Krátky zoznam sa nakreslí celý. */
  const KRATKY = 120, NAVYSE = 8
  const od = $derived(pocet() <= KRATKY ? 0 : Math.max(0, Math.min(pocet() - 1, Math.floor(hore / vyska) - NAVYSE)))
  const po = $derived(pocet() <= KRATKY ? pocet() : okno ? Math.min(pocet(), Math.ceil((hore + okno) / vyska) + NAVYSE) : 0)
  const vidOd = $derived(Math.max(0, Math.floor(hore / vyska) - 2)), vidPo = $derived(okno ? Math.max(0, Math.min(pocet(), Math.ceil((hore + okno) / vyska) + 2)) : 0)
  function zmeraj() {
    if (!koren || !plocha) return
    hore = sam ? plocha.scrollTop : plocha.getBoundingClientRect().top - koren.getBoundingClientRect().top
    okno = plocha.clientHeight
  }
  return {
    get od() { return od },
    get po() { return po },
    /** ktoré riadky sú naozaj na obrazovke */
    get vidno(): [number, number] { return [vidOd, Math.max(vidOd, vidPo)] },
    get pred() { return od * vyska },
    get za() { return Math.max(0, pocet() - po) * vyska },
    /** Na prvok s riadkami; `sam` = posúva sa on, inak celá stránka. */
    pripoj(n: HTMLElement) {
      koren = n
      plocha = sam ? n : n.closest<HTMLElement>('.posuv')!
      zmeraj()
      const r = new ResizeObserver(zmeraj), stranka = n.closest('.stranka')
      for (const x of [n, plocha, stranka]) if (x) r.observe(x)
      plocha.addEventListener('scroll', zmeraj, { passive: true })
      return { destroy() { r.disconnect(); plocha!.removeEventListener('scroll', zmeraj) } }
    },
  }
}
