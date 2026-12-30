<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Okno na jednu adresu. Kým sa skúša, ostáva otvorené; keď sa to nepodarí, povie prečo a adresa v ňom ostane. */
  let { text = $bindable(''), skusa = false, chyba = '', otvor, zavri }: { text?: string; skusa?: boolean; chyba?: string; otvor: (t: string) => void; zavri: () => void } = $props()
  const zameraj = (n: HTMLInputElement) => { n.focus(); n.select() }
</script>

<svelte:window onkeydowncapture={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); zavri() } }} />
<div class="zastri" role="presentation" onpointerdown={(e) => { if (e.target === e.currentTarget) zavri() }}>
  <div class="okno" role="dialog" aria-modal="true" aria-label="Otvoriť adresu"><form onsubmit={(e) => { e.preventDefault(); if (text.trim() && !skusa) otvor(text.trim()) }}>
    <h2>Otvoriť adresu</h2>
    <label class:zle={!!chyba}><Ikona meno="svet" v={20} /><input id="otvorit-adresu" use:zameraj bind:value={text} readonly={skusa} placeholder="https://…" aria-label="Adresa videa alebo rádia" aria-describedby="otvorit-stav" aria-invalid={!!chyba} autocomplete="off" spellcheck="false" /></label>
    <p id="otvorit-stav" class:chyba role={chyba ? 'alert' : undefined}>{#if skusa}<i></i>Skúšam adresu …{:else}{chyba || 'Vlož priamy odkaz na video, stanicu alebo rádio. Program si ho neuloží.'}{/if}</p>
    <div class="tl-rad"><button type="button" class="tl velke" onclick={zavri}>Zrušiť</button><button class="tl hlavne velke" disabled={!text.trim() || skusa}><Ikona meno="hrat" v={19} />Prehrať</button></div>
  </form></div>
</div>

<style>
  .zastri { position: fixed; inset: 0; z-index: 55; display: grid; grid-template-columns: minmax(0, 1fr); place-items: center; padding: 20px; background: rgb(6 12 28 / 0.42); }
  .okno { width: 560px; max-width: 100%; padding: 26px 28px 24px; border-radius: 20px; background: var(--plocha); color: var(--text); box-shadow: var(--tien); animation: dnu 0.18s var(--plynule); } @keyframes dnu { from { opacity: 0; transform: scale(0.98) translateY(-6px); } }
  h2 { font-size: 21px; } label { display: flex; align-items: center; gap: 12px; margin-top: 16px; padding: 0 14px; border-radius: 12px; background: var(--pozadie); box-shadow: inset 0 0 0 1.5px var(--ciara-2); color: var(--text-3); } label:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); } label.zle { box-shadow: inset 0 0 0 2px var(--zle); }
  input { flex: 1; min-width: 0; height: 50px; border: 0; background: none; color: var(--text); font-size: 16px; } input:focus-visible { outline: none; } input::placeholder { color: var(--text-3); }
  p { display: flex; align-items: center; gap: 10px; min-height: 44px; margin-top: 10px; color: var(--text-2); } p.chyba { color: var(--zle); font-weight: 600; } p i { flex: none; width: 18px; height: 18px; border-radius: 50%; border: 2.5px solid var(--ciara-2); border-top-color: var(--akcent); animation: toc 0.9s linear infinite; } @keyframes toc { to { transform: rotate(1turn); } }
  .tl-rad { display: flex; justify-content: flex-end; gap: 10px; margin-top: 14px; } .tl:disabled { opacity: 0.45; }
</style>
