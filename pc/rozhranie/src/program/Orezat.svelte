<script lang="ts">
  import Strihac from '../komponenty/stiahnute/Strihac.svelte'
  import type { Hotova } from '../komponenty/stiahnute/stiahnute'
  import { hra } from './hra.svelte'
  import { obraz as miesto } from './obraz.svelte'
  import { orezanie as o } from './orezanie.svelte'
  /** Editor orezania so skutočným obrazom z prehrávača. */
  let { h }: { h: Hotova } = $props()
  const u = $derived(o.udaje!)
  const cele = $derived(u.od_ms === 0 && u.do_ms === u.trvanie_ms)
  $effect(() => { if (o.priebeh.stav === 'hotovo') o.ukazNovy() })
  $effect(() => () => o.zavri())
  /* Keď človek pustí niečo iné, editor sa zavrie; to, čo hralo pred ním, ho nezavrie. */
  let nas = false
  $effect(() => { if (hra.strih) nas = true; else if (nas && hra.je) o.zavri() })
  $effect(() => {
    if (!o.hra) return
    const c = setInterval(hra.tik, 100)
    return () => clearInterval(c)
  })
</script>

{#snippet obraz()}<div class:cierna={!o.vidno} use:miesto.strih></div>{#if o.chyba}<p>{o.chyba}</p>{/if}{/snippet}
<Strihac {h} celkom={u.trvanie_ms} snimka={o.snimka} znacky={cele ? [] : [u.od_ms, u.do_ms]} bind:od={o.od} bind:po={o.po} p={o.prehravac} priebeh={o.priebeh} {obraz} zive novy={o.subor?.novy_ms} chyba={o.subor?.chyba}
  poznamka={u.presne ? undefined : 'Pred začiatkom môže ostať najviac pár sekúnd navyše, tento druh obrazu sa inak odrezať nedá.'} orez={o.orez} zrus={o.zrus} nechaj={o.nechaj} vrat={o.vrat} zavri={o.zavri} />

<style>
  div { position: absolute; inset: 0; border-radius: inherit; } .cierna { background: #000; }
  p { position: absolute; inset: 0; display: grid; place-items: center; padding: 24px; color: #fff; text-align: center; }
</style>
