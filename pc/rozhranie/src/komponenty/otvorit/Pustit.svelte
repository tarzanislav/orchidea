<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Kým človek niečo ťahá nad oknom: celé okno povie, že to tu môže pustiť. */
  let { hra = false }: { /** práve sa niečo prehráva */ hra?: boolean } = $props()
</script>

<div class="pustit" role="status"><div><span><Ikona meno="hrat" v={44} /></span><h2>Sem to pusť a prehrá sa</h2><p>{hra ? 'To, čo hrá teraz, sa zavrie a miesto si zapamätá.' : 'Súbor, priečinok alebo odkaz na video z prehliadača'}</p></div></div>

<style>
  .pustit { position: fixed; inset: 0; z-index: 70; padding: 18px; background: rgb(6 12 28 / 0.88); color: #fff; pointer-events: none; animation: dnu 0.14s; } @keyframes dnu { from { opacity: 0; } }
  .pustit > div { display: grid; place-content: center; justify-items: center; gap: 8px; height: 100%; border: 3px dashed rgb(255 255 255 / 0.62); border-radius: 22px; text-align: center; }
  span { display: grid; place-items: center; width: 104px; height: 104px; margin-bottom: 14px; border-radius: 50%; background: var(--akcent); color: var(--na-akcente); } h2 { font-size: 30px; font-weight: 850; } p { font-size: 17px; color: rgb(255 255 255 / 0.9); }
</style>
