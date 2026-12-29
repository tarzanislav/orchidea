<script lang="ts">
  import Ikona from './Ikona.svelte'
  import Kvet from './Kvet.svelte'
  import type { CastPonuky, Hladanie, Kategoria, StavStahovania } from './kostra'
  /** Ponuka otvoreného modulu: hľadanie, stránky, kategórie otvorenej stránky a dole stav sťahovania. */
  let { popis, hladanie, casti, kategorie = [], stav, stahovanie }: { popis: string; hladanie?: Hladanie; casti: CastPonuky[]; kategorie?: Kategoria[]; stav: StavStahovania; stahovanie: () => void } = $props()
  const cislo = (n: number) => n.toLocaleString('sk')
</script>

<nav class="bok" aria-label={popis}>
  {#if hladanie}{@const h = hladanie}<label class="hladat sirsie"><Ikona meno="hladat" v={17} /><input id="hladat-v-module" value={h.text} oninput={(e) => h.zmen(e.currentTarget.value)} onkeydown={(e) => { if (e.key === 'Enter') h.potvrd?.(); else if (e.key === 'Escape' && h.text) { e.stopPropagation(); h.zmen(''); h.potvrd?.() } }} placeholder={h.popis} aria-label={h.popis} autocomplete="off" />{#if h.text}<button onclick={() => { h.zmen(''); h.potvrd?.() }} aria-label="Zmazať hľadanie" title="Zmazať"><Ikona meno="x" v={15} /></button>{/if}</label>{/if}
  <div class="posun posuv">
    {#each casti as { nadpis, polozky } (nadpis)}
      {#if nadpis}<h2>{nadpis}</h2>{/if}
      <ul>
        {#each polozky as p (p.id)}
          <li class:tem={p.moznosti} class:otv={p.otvorene}><button aria-current={p.je ? 'page' : undefined} onclick={p.otvor} oncontextmenu={p.moznosti} title={p.text}><Ikona meno={p.ikona} v={21} /><span>{p.text}</span>{#if p.pocet}<small class="cisla">{cislo(p.pocet)}</small>{/if}</button>
            {#if p.moznosti}<button class="bodky" data-ponuka onclick={p.moznosti} aria-haspopup="menu" aria-label={`Možnosti zoznamu ${p.text}`} title="Možnosti"><Ikona meno="viac" v={18} /></button>{/if}</li>
        {/each}
      </ul>
    {/each}
    {#if kategorie.length}
      <div class="kat sirsie">
        <h2>Kategórie</h2>
        <ul>
          {#each kategorie as k (k.id)}
            <li class:vyb={k.je}>
              <button aria-pressed={k.je} onclick={k.vyber} title={k.popis}><span>{k.text}</span>{#if k.pocet != null}<small class="cisla">{cislo(k.pocet)}</small>{/if}</button>
              {#if k.uprav}<button class="pripni je" onclick={k.uprav.urob} aria-label={k.uprav.text} title={k.uprav.text}><Ikona meno="nastavenia" v={16} /></button>{/if}
              {#if k.pripni}<button class="pripni" class:je={k.pripnuta} onclick={k.pripni} aria-label={`${k.pripnuta ? 'Odopnúť' : 'Pripnúť hore'} ${k.text}`} title={k.pripnuta ? 'Odopnúť' : 'Pripnúť hore'}><Ikona meno="spendlik" v={16} /></button>{/if}
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  </div>
  <button class="prave" onclick={stahovanie}>
    <Kvet p={stav.podiel} stoji={stav.stoji} />
    <span><b class="cisla">{stav.hore}</b><small>{stav.dole}</small></span>
  </button>
</nav>

<style>
  nav { grid-area: bok; display: flex; flex-direction: column; gap: 10px; padding: 10px 0 14px; background: var(--panel); min-height: 0; }
  .posun { flex: 1; min-height: 0; padding: 0 12px; scrollbar-color: transparent transparent; } .posun:hover { scrollbar-color: var(--ciara-2) transparent; }
  h2 { margin: 18px 12px 6px; font: 600 13px var(--pismo); letter-spacing: 0; color: var(--text-3); }
  li + li { margin-top: 2px; }
  li button { display: flex; align-items: center; gap: 13px; width: 100%; height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; color: var(--text-2); transition: background-color 0.15s, color 0.15s; }
  li button:hover { background: var(--plocha); color: var(--text); }
  li button[aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  li span { flex: 1; overflow-wrap: anywhere; }
  .tem { position: relative; } .tem .bodky { position: absolute; right: 4px; top: 4px; width: 32px; height: 32px; padding: 0; justify-content: center; border-radius: 9px; opacity: 0; background: var(--plocha); color: var(--text-2); } .tem .bodky:hover { background: var(--plocha-2); } .tem:hover .bodky, .tem .bodky:focus-visible, .otv .bodky { opacity: 1; }
  .kat li { position: relative; display: flex; border-radius: 10px; } .kat li:hover { background: var(--plocha); } .kat li.vyb { background: var(--plocha-2); }
  .kat li button { height: auto; min-height: 34px; padding: 6px 12px; border-radius: 10px; line-height: 1.28; font-size: 14.5px; background: none; } .kat .vyb button { color: var(--text); }
  li small { font-size: 13px; font-weight: 550; color: var(--text-3); } [aria-current] small { color: inherit; }
  .kat small { font-size: 13px; font-weight: 550; color: var(--text-3); }
  .kat .pripni { flex: none; width: 32px; padding: 0; justify-content: center; opacity: 0; } .kat li:hover .pripni, .kat .pripni.je, .kat .pripni:focus-visible { opacity: 1; } .kat .pripni.je { color: var(--akcent-text); }
  .hladat { display: flex; align-items: center; gap: 8px; height: 40px; flex: none; margin: 0 12px; padding: 0 11px; border-radius: 10px; background: var(--plocha); color: var(--text-3); box-shadow: inset 0 0 0 1px var(--ciara); } .hladat input { flex: 1; width: 100%; border: 0; background: none; color: var(--text); font-size: 14px; } .hladat input::placeholder { color: var(--text-3); } .hladat input:focus-visible { outline: none; } .hladat:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); }
  .prave { display: flex; align-items: center; gap: 12px; margin: 0 12px; padding: 10px 12px; border-radius: 14px; background: var(--plocha); }
  .prave:hover { background: var(--plocha-2); }
  .prave b { display: block; font: 750 17px/1.2 var(--pismo-titul); }
  .prave small { font-size: 13px; color: var(--text-3); }
  @media (max-width: 640px) {
    nav, .posun { padding: 0; } .posun { display: flex; gap: 6px; padding: 8px 14px; overflow-x: auto; scrollbar-width: none; }
    ul { display: contents; } li + li { margin: 0; } li { flex: none; }
    li button { height: 36px; padding: 0 14px; gap: 8px; border-radius: 18px; background: var(--plocha); font-size: 14px; }
    h2, .prave, .sirsie { display: none; }
  }
</style>
