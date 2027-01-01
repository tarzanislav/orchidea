<script lang="ts">
  import { type Snippet, untrack } from 'svelte'
  /** Mriežka plagátov alebo iných rovnako vysokých kariet. Kreslí len riadky, ktoré vidno, preto unesie aj desaťtisíce titulov; posúva sa celá stránka. */
  let { pocet, prvok, karta, tvorec = false, vidno }: { pocet: number; prvok: Snippet<[number]>; /** rozmery karty, keď to nie je plagát */ karta?: { sirka: number; vyska: number; medzera: number }; /** štvorcové obaly albumov */ tvorec?: boolean; /** ktoré prvky sú na obrazovke */ vidno?: (od: number, po: number) => void } = $props()
  /* Pod plagátom je medzera 9, názov 15 a údaj 13 bodov písma s riadkom 1,45. */
  const POD = 9 + 15 * 1.45 + 13 * 1.45, POD_ALBUMOM = 10 + 15 * 1.45 + 13.5 * 1.45
  let koren: HTMLElement | undefined = $state(), plocha: HTMLElement | undefined
  let w = $state(0), siroke = $state(true), hore = $state(0), vyskaOkna = $state(0)
  const uzke = $derived(w < 560)
  const najmenej = $derived(karta ? Math.min(w || 1, karta.sirka) : tvorec ? (siroke ? 168 : 130) : uzke ? 104 : 158), mX = $derived(karta?.medzera ?? (tvorec ? 20 : uzke ? 12 : 18)), mY = $derived(karta?.medzera ?? (uzke && !tvorec ? 18 : 26))
  const stlpcov = $derived(Math.max(1, Math.floor((w + mX) / (najmenej + mX))))
  const sirka = $derived((w - mX * (stlpcov - 1)) / stlpcov)
  const riadok = $derived((karta?.vyska ?? (tvorec ? sirka + POD_ALBUMOM : sirka * 1.5 + POD)) + mY)
  const riadkov = $derived(Math.ceil(pocet / stlpcov))
  const od = $derived(Math.max(0, Math.floor(-hore / riadok) - 1) * stlpcov)
  const po = $derived(w ? Math.min(pocet, Math.max(0, Math.ceil((vyskaOkna - hore) / riadok) + 1) * stlpcov) : 0)
  const prvky = $derived(Array.from({ length: Math.max(0, po - od) }, (_, i) => od + i))
  $effect(() => { const [a, b] = [od, po]; if (b > a) untrack(() => vidno?.(a, b)) })
  /** Zistí, čo je vidieť; netreba, keď sa posúva človek. */
  export function zmeraj() {
    if (!koren || !plocha) return
    w = koren.clientWidth
    siroke = innerWidth > 760
    hore = koren.getBoundingClientRect().top - plocha.getBoundingClientRect().top
    vyskaOkna = plocha.clientHeight
  }
  function pripoj(n: HTMLElement) {
    koren = n
    plocha = n.closest<HTMLElement>('.posuv')!
    zmeraj()
    const r = new ResizeObserver(zmeraj)
    r.observe(n)
    r.observe(plocha)
    /* Keď sa zmení niečo nad mriežkou, posunie sa aj ona. */
    const stranka = n.closest('.stranka')
    if (stranka) r.observe(stranka)
    plocha.addEventListener('scroll', zmeraj, { passive: true })
    return { destroy() { r.disconnect(); plocha!.removeEventListener('scroll', zmeraj) } }
  }
  /** Posunie stránku na riadok s prvkom `i`; na väčšiu diaľku skočí, aby sa cestou nenačítavalo všetko medzi tým. */
  export function skoc(i: number) {
    const o = hore + Math.floor(i / stlpcov) * riadok - 16
    plocha?.scrollBy({ top: o, behavior: Math.abs(o) < 2 * vyskaOkna ? 'smooth' : 'auto' })
  }
</script>

<div class="mriezka" use:pripoj style:height={riadkov ? `${riadkov * riadok - mY}px` : 0}>
  {#each prvky as i (i)}<div style:width={`${sirka}px`} style:transform={`translate(${(i % stlpcov) * (sirka + mX)}px, ${Math.floor(i / stlpcov) * riadok}px)`}>{@render prvok(i)}</div>{/each}
</div>

<style>
  .mriezka { position: relative; } div > div { position: absolute; left: 0; top: 0; }
</style>
