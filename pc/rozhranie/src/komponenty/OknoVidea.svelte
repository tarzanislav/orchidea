<script lang="ts">
  /** Miesto, cez ktoré vidno obraz prehrávača. Obraz kreslí program pod stránkou, stránka preto musí byť v tom mieste
   *  celá priehľadná (pozadie s výrezom má Kostra). Vyplní rodiča; nesmie byť v časti, ktorá sa roluje. */
  let { vidno, plocha }: { /** obraz už je pripravený, dovtedy čierna */ vidno: boolean; /** kde v okne je, v bodoch obrazovky; `null` = skryť */ plocha: (kde: { x: number; y: number; sirka: number; vyska: number } | null) => void } = $props()
  let el = $state<HTMLElement>()
  const koren = document.documentElement
  $effect(() => {
    const main = el!.closest('main')
    let naposledy = ''
    function vyrez(e: HTMLElement, x: number, y: number, w: number, h: number) { for (const [k, v] of [['x', x], ['y', y], ['w', w], ['h', h]] as const) e.style.setProperty(`--vyrez-${k}`, `${v}px`) }
    function zmeraj() {
      const r = el!.getBoundingClientRect(), v = devicePixelRatio, b = (n: number) => Math.round(n * v)
      const kde = { x: b(r.left), y: b(r.top), sirka: b(r.right) - b(r.left), vyska: b(r.bottom) - b(r.top) }
      if (naposledy === (naposledy = JSON.stringify(kde))) return
      const [x, y, w, h] = [kde.x / v, kde.y / v, kde.sirka / v, kde.vyska / v], m = main?.getBoundingClientRect()
      vyrez(koren, x, y, w, h)
      if (main && m) vyrez(main, x - m.left, y - m.top, w, h)
      plocha(kde)
    }
    const o = new ResizeObserver(zmeraj)
    o.observe(el!)
    if (main) o.observe(main)
    addEventListener('resize', zmeraj)
    zmeraj()
    return () => { o.disconnect(); removeEventListener('resize', zmeraj); plocha(null) }
  })
  $effect(() => {
    if (!vidno) return
    koren.dataset.obraz = ''
    return () => { delete koren.dataset.obraz }
  })
</script>

<div bind:this={el} class:cierna={!vidno}></div>

<style>
  div { position: absolute; inset: 0; border-radius: inherit; } .cierna { background: #000; }
</style>
