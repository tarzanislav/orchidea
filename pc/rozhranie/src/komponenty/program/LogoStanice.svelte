<script module lang="ts">
  /** Logo → podklad, aby ho bolo vidno: biele na bielej ploche a čierne v noci by zaniklo. Meria sa raz. */
  const podklady = new Map<string, '' | 'svetle' | 'tmave'>()
  const BODOV = 24
  function podkladPre(o: HTMLImageElement): '' | 'svetle' | 'tmave' {
    const k = new OffscreenCanvas(BODOV, BODOV).getContext('2d', { willReadFrequently: true })
    if (!k) return ''
    k.drawImage(o, 0, 0, BODOV, BODOV)
    const d = k.getImageData(0, 0, BODOV, BODOV).data
    let viditelne = 0, svetle = 0, tmave = 0
    for (let i = 0; i < d.length; i += 4) {
      if (d[i + 3]! < 100) continue
      const jas = (d[i]! * 0.2126 + d[i + 1]! * 0.7152 + d[i + 2]! * 0.0722) / 255
      viditelne++; if (jas > 0.8) svetle++; if (Math.max(d[i]!, d[i + 1]!, d[i + 2]!) < 75) tmave++
    }
    // logo s vlastným pozadím vypĺňa celý obrázok, podklad nepotrebuje
    if (!viditelne || viditelne > BODOV * BODOV * 0.95) return ''
    return svetle > viditelne * 0.7 ? 'svetle' : tmave > viditelne * 0.7 ? 'tmave' : ''
  }
</script>

<script lang="ts">
  import type { StanicaTv } from './tv'
  /** Logo stanice; kým obrázok nie je, sú to začiatočné písmená na jej farbe. */
  let { s, v = 32, p = 13, r = 9, podklad = true }: { s: StanicaTv; v?: number; p?: number; r?: number; /** svetlému logu dať tmavý podklad (a naopak) */ podklad?: boolean } = $props()
  let trieda = $state('')
  $effect(() => { trieda = podklady.get(s.logo ?? '') ?? '' })
  function nacitane(e: Event) {
    const o = e.currentTarget as HTMLImageElement
    if (!podklady.has(o.src)) { let t: '' | 'svetle' | 'tmave' = ''; try { t = podkladPre(o) } catch { /* obrázok sa zmerať nedá, ostane bez podkladu */ } podklady.set(o.src, t) }
    trieda = podklady.get(o.src)!
  }
</script>

{#if s.logo}<img class="logo {podklad ? trieda : ''}" src={s.logo} alt="" style:width={`${v}px`} style:height={`${v}px`} onload={nacitane} />{:else}<span class="logo" style:background={s.farba} style:width={`${v}px`} style:height={`${v}px`} style:font-size={`${p}px`} style:border-radius={`${r}px`}>{s.skratka}</span>{/if}

<style>
  .logo { flex: none; display: grid; place-items: center; color: #fff; font: 850 13px var(--pismo-titul); object-fit: contain; }
  .svetle, .tmave { box-sizing: border-box; }
  :global([data-rezim='den']) .svetle { padding: 3px; border-radius: 8px; background: oklch(36% 0.03 256); }
  :global([data-rezim='noc']) .tmave { padding: 3px; border-radius: 8px; background: oklch(93% 0.01 256); }
</style>
