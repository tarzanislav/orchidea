<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona, { type MenoIkony } from '../Ikona.svelte'
  /** Rám Nastavení: vľavo časti, vpravo riadky. Každá časť je `<section id=…>`; vzhľad riadkov je tu, aby bol v návrhu aj v programe rovnaký. */
  let { casti, children }: { casti: { id: string; text: string; ikona: MenoIkony }[]; children: Snippet } = $props()
  let aktivna = $state('')
  function skoc(id: string) { aktivna = id; document.getElementById(id)?.scrollIntoView({ behavior: 'smooth', block: 'start' }) }
</script>

<div class="stranka">
  <h1>Nastavenia</h1>
  <div class="dva">
    <nav aria-label="Časti nastavení">{#each casti as c, i (c.id)}<button data-cast={c.id} aria-current={aktivna === c.id || (!aktivna && !i) ? 'true' : undefined} onclick={() => skoc(c.id)}><Ikona meno={c.ikona} />{c.text}</button>{/each}</nav>
    <div class="casti">{@render children()}</div>
  </div>
</div>

<style>
  .dva { display: grid; grid-template-columns: 200px minmax(0, 820px); gap: 44px; margin-top: 24px; align-items: start; }
  nav { position: sticky; top: 24px; display: grid; gap: 2px; } nav button { display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 12px; border-radius: 10px; font-weight: 600; color: var(--text-2); } nav button:hover { background: var(--plocha); } nav [aria-current] { background: var(--plocha); color: var(--text); }
  .casti > :global(section) { scroll-margin-top: 20px; } .casti > :global(section + section) { margin-top: 42px; } .casti > :global(section > h2) { font-size: 22px; font-weight: 800; margin-bottom: 8px; }
  .casti :global {
    .riadok { display: flex; align-items: center; justify-content: space-between; gap: 14px 28px; min-height: 68px; padding: 12px 0; border-bottom: 1px solid var(--ciara); } .riadok > span { flex: 1; min-width: 0; } .hore { align-items: flex-start; }
    .riadok b { display: block; font-weight: 650; } .riadok small { display: block; margin-top: 2px; font-size: 13.5px; color: var(--text-3); } .riadok .vzorka { color: var(--text); line-height: 1.3; }
    .segment { display: flex; padding: 3px; border-radius: 12px; background: var(--plocha-2); } .segment button { height: 34px; padding: 0 15px; border-radius: 9px; font-weight: 600; font-size: 14px; color: var(--text-2); white-space: nowrap; } .segment [aria-pressed='true'] { background: var(--plocha); color: var(--text); box-shadow: 0 1px 4px rgb(0 0 0 / 0.18); }
    ol { margin: 0; padding: 0; list-style: none; width: 270px; } li { display: flex; align-items: center; gap: 10px; height: 42px; padding: 0 6px 0 12px; border-radius: 10px; background: var(--plocha); font-weight: 600; } li + li { margin-top: 5px; } li > span { width: 14px; color: var(--text-3); } li button { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 8px; color: var(--text-2); } li button:first-of-type { margin-left: auto; } li .vyssie { transform: rotate(180deg); } li button:hover { background: var(--plocha-2); } li button:disabled { opacity: 0.25; }
    .pos { display: flex; align-items: center; gap: 14px; width: 270px; } .pos output { min-width: 52px; text-align: right; font-weight: 650; }
    .krok { display: flex; align-items: center; border-radius: 11px; background: var(--plocha-2); } .krok button { width: 40px; height: 38px; font-size: 19px; font-weight: 600; text-align: center; border-radius: 11px; } .krok button:hover { background: color-mix(in oklab, var(--plocha-2), var(--text) 10%); } .krok output { text-align: center; min-width: 58px; font-weight: 650; }
    .riadok input[role='switch'] { appearance: none; flex: none; width: 46px; height: 27px; margin: 0; border-radius: 14px; background: var(--ciara-2); cursor: pointer; transition: background-color 0.18s; } .riadok input[role='switch']::before { content: ''; display: block; width: 21px; height: 21px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .riadok input[role='switch']:checked { background: var(--akcent); } .riadok input[role='switch']:checked::before { transform: translateX(19px); } label.riadok { cursor: pointer; }
    .svetlo { display: inline-block; width: 9px; height: 9px; margin-right: 9px; border-radius: 50%; background: var(--ciara-2); } .svetlo.ok { background: var(--dobre); }
  }
  :global([data-rezim='noc']) .casti :global(.segment [aria-pressed='true']) { background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); }
  @media (max-width: 1100px) { .dva { grid-template-columns: minmax(0, 1fr); gap: 20px; } nav { position: static; display: flex; overflow-x: auto; } nav button { flex: none; } }
  @media (max-width: 640px) { .casti :global { .riadok { flex-wrap: wrap; } .riadok:has(.segment, ol, .pos) > span, .riadok.pod > span { flex-basis: 100%; } label.riadok { flex-wrap: nowrap; } } }
</style>
