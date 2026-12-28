<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, chod, hraj, hrajStanicu, prepniPozriet, stiahni } from '../lib/stav.svelte'
  import { TERAZ, cas, stanice, type Relacia, type Stanica } from '../lib/udaje'
  const polozky = $derived(app.pozriet.flatMap(({ stanica, od }) => { const s = stanice.find((x) => x.id === stanica), r = s?.program.find((x) => x.od === od); return s && r ? [{ s, r }] : [] }).sort((a, b) => a.r.od - b.r.od))
  const skupiny = $derived<[string, typeof polozky][]>([['Prehrať môžeš hneď', polozky.filter(({ r }) => r.od <= TERAZ)], ['Ešte len príde', polozky.filter(({ r }) => r.od > TERAZ)]])
  function prehraj(s: Stanica, r: Relacia) { if (r.do > TERAZ) hrajStanicu(s); else hraj({ druh: 'tv', nazov: s.nazov, pod: `Z archívu, dnes ${cas(r.od)}`, stanica: s }, true) }
</script>

<div class="stranka">
  <div class="hlava"><h1>Na zhliadnutie</h1><span class="tlmene cisla">{polozky.length || ''}</span><span class="volno"></span>{#if polozky.length}<button class="tl" onclick={() => chod('program')}><Ikona meno="program" v={18} />Pridať z TV programu</button>{/if}</div>
  {#if !polozky.length}<Prazdne ikona="oko" kresba="po-skonceni-vysielania" nadpis="Zatiaľ tu nič nie je" text="V TV programe zapni hore Na zhliadnutie a poklikaj relácie, ktoré chceš vidieť."><button class="tl hlavne" onclick={() => chod('program')}>Otvoriť TV program</button></Prazdne>{/if}
  {#if polozky.length}<p class="tlmene histra">{app.ano.histra ? 'Zoznam sa zapisuje aj do Histry, do zoznamu Z TV programu – chcem vidieť.' : 'Po pripojení Histry sa bude zapisovať aj tam.'}</p>{/if}
  {#each skupiny as [n, z] (n)}{#if z.length}
    <section><h2>{n}</h2><ul>
      {#each z as { s, r } (s.id + r.od)}
        <li><span class="ob"><Obraz scena={s.scena} paleta={s.paleta} /></span><span class="t"><b>{r.nazov}</b><small class="cisla">{s.nazov} · dnes {cas(r.od)} – {cas(r.do)} · {trvanie(r.do - r.od)}</small></span>
          {#if r.od <= TERAZ}<button class="tl hlavne" onclick={() => prehraj(s, r)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{:else}<span class="pripom"><Ikona meno="zvonec" v={17} />Pripomeniem 5&nbsp;minút vopred</span>{/if}
          <button class="tl ikona" onclick={() => stiahni({ nazov: r.nazov, pod: `Z archívu stanice ${s.nazov} · dnes ${cas(r.od)}`, scena: s.scena, paleta: s.paleta, gb: 2.4 })} aria-label={`${S.stiahnut} ${r.nazov}`} title={S.stiahnut} disabled={!s.archiv}><Ikona meno="stiahnut" v={18} /></button>
          <button class="tl tiche ikona" onclick={() => prepniPozriet(s.id, r.od)} aria-label={`Odobrať ${r.nazov}`} title="Odobrať"><Ikona meno="x" v={18} /></button></li>
      {/each}
    </ul></section>{/if}{/each}
</div>

<style>
  .hlava { margin-bottom: 6px; } .histra { margin-bottom: 20px; }
  section + section { margin-top: 30px; } h2 { margin-bottom: 12px; } li { display: flex; align-items: center; gap: 10px; padding: 10px 14px 10px 10px; border-radius: 14px; background: var(--plocha); } li + li { margin-top: 6px; }
  .ob { position: relative; flex: none; width: 116px; aspect-ratio: 16 / 9; border-radius: 10px; } .t { flex: 1; padding: 0 8px; } b, small { display: block; } b { font-weight: 700; font-size: 16px; } small { font-size: 13.5px; color: var(--text-2); }
  .pripom { display: flex; align-items: center; gap: 8px; color: var(--text-2); font-size: 14px; } .tl:disabled { opacity: 0.4; cursor: default; }
  @media (max-width: 760px) { li { flex-wrap: wrap; } }
</style>
