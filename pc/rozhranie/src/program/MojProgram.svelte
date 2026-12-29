<script lang="ts">
  import Zostavit from '../komponenty/program/Zostavit.svelte'
  import { MOJ, S_ARCHIVOM, VSETKY, vyber } from './stanice.svelte'
  import { app, chod, cisty, oznam, zmenMoje } from './stav.svelte'
  import { stanicaTv } from './tv.svelte'
  const kategorie = $derived(new Map(app.kategorie.map((k) => [k.id, k.meno])))
  const vsetky = $derived(app.stanice.map((s) => ({ s, kategoria: s.kategoria, archiv: s.archiv, nazov: cisty(s.meno), tv: stanicaTv(s, kategorie) })))
  function stanice(skupina: string | null, q: string) {
    const h = cisty(q.trim())
    return vsetky.filter((x) => (!h || x.nazov.includes(h)) && (skupina === null || skupina === VSETKY || (skupina === S_ARCHIVOM ? x.archiv > 0 : x.kategoria === skupina))).map((x) => x.tv)
  }
</script>

<Zostavit {stanice} moje={vyber.moje.map((s) => s.kluc)} zmen={zmenMoje} skupiny={[{ id: VSETKY, text: 'Všetky' }, { id: S_ARCHIVOM, text: 'S archívom' }, ...vyber.kategorie.map((k) => ({ id: k.id, text: k.meno }))]}
  hotovo={() => { vyber.vyber(MOJ); chod('program') }} {oznam} dovetok="Poradie si uloží samo." />
