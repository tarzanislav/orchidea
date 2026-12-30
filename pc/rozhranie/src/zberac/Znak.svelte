<script module lang="ts">
  /** Znaky schváleného návrhu okna zberača. */
  const I = {
    prehlad: '<path d="M4 11.2 12 4.5l8 6.7V19a1.5 1.5 0 0 1-1.5 1.5H15V15H9v5.5H5.5A1.5 1.5 0 0 1 4 19z"/>',
    merania: '<path d="M12 3.5v2M5.300 6.800l1.400 1.400M18.700 6.800l-1.400 1.400M3.500 16a8.500 8.500 0 0 1 17 0M12 16l3.500-5"/><circle cx="12" cy="16" r="1.300"/>',
    grafy: '<path d="M4 4.500V19.500h16M7.500 15l3.500-4.500 3 2.500 5-6.500"/>',
    aktualizacie: '<path d="M12 4v11m-4.500-4.200L12 15.300l4.500-4.500M4.500 19.500h15"/>',
    dennik: '<path d="M8.500 6.500h11M8.500 12h11M8.500 17.500h11"/><circle cx="4.700" cy="6.500" r=".8"/><circle cx="4.700" cy="12" r=".8"/><circle cx="4.700" cy="17.500" r=".8"/>',
    nastavenia: '<path d="M4 7.500h8M17 7.500h3M4 16.500h3M12 16.500h8"/><circle cx="14.500" cy="7.500" r="2.500"/><circle cx="9.500" cy="16.500" r="2.500"/>',
    export: '<path d="M12 15V4m-4 3.800L12 4l4 3.800M5 13v5.500A1.500 1.500 0 0 0 6.500 20h11a1.500 1.500 0 0 0 1.500-1.500V13"/>',
    slnko: '<circle cx="12" cy="12" r="3.800"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.600 5.600 7 7M17 17l1.400 1.400M5.600 18.400 7 17M17 7l1.400-1.400"/>',
    mesiac: '<path d="M19.500 14.200A8 8 0 0 1 9.800 4.500a8 8 0 1 0 9.700 9.700z"/>',
    hladat: '<circle cx="11" cy="11" r="6.500"/><path d="m16 16 4.500 4.500"/>',
    spat: '<path d="M14.500 5.500 8 12l6.500 6.500"/>',
    ok: '<circle cx="12" cy="12" r="8.500"/><path d="m8.300 12.300 2.600 2.600 4.900-5.400"/>',
    pozor: '<path d="M12 4 21 19.500H3z"/><path d="M12 10v4.500M12 17v.2"/>',
    zasah: '<path d="M8.300 3.500h7.400l4.800 4.800v7.400l-4.800 4.800H8.300l-4.800-4.800V8.300z"/><path d="M12 7.800v5M12 16v.2"/>',
    vypnuta: '<path d="M12 3.500v8M7 6.300a7.500 7.500 0 1 0 10 0"/>',
    pracuje: '<path d="M19.500 12a7.500 7.500 0 0 1-13.300 4.700M4.500 12a7.500 7.500 0 0 1 13.300-4.700M17.800 3.500v3.800H14M6.200 20.500v-3.800H10"/>',
    neozyva: '<circle cx="12" cy="12" r="8.500"/><path d="M9.700 9.600a2.400 2.400 0 1 1 3.500 2.200c-.8.4-1.200 1-1.200 1.800M12 16.300v.2"/>',
    info: '<circle cx="12" cy="12" r="8.500"/><path d="M12 11v5.500M12 7.800v.2"/>',
    bodka: '<circle cx="12" cy="12" r="2.500"/>',
    priecinok: '<path d="M3.500 7A1.500 1.500 0 0 1 5 5.500h4l2 2.500h8A1.500 1.500 0 0 1 20.500 9.500V17.500A1.500 1.500 0 0 1 19 19H5A1.500 1.500 0 0 1 3.500 17.500z"/>',
    sneh: '<path d="M12 3v18M4.200 7.500l15.600 9M19.800 7.500l-15.600 9"/>',
    oblak: '<path d="M7 18.500a4 4 0 0 1-.5-8 5.500 5.500 0 0 1 10.600 1.200A3.500 3.500 0 0 1 17 18.500z"/>',
  } as const
  export type MenoZnaku = keyof typeof I
  /** Čo znak hovorí čítačke obrazovky, keď pri ňom nie je slovo. */
  export const SLOVA: Partial<Record<MenoZnaku, string>> = { ok: 'V poriadku', pracuje: 'Pracuje', pozor: 'Pozor', zasah: 'Treba zásah', vypnuta: 'Vypnutá', neozyva: 'Neozýva sa' }
</script>

<script lang="ts">
  let { meno, slovo = false }: { meno: MenoZnaku; slovo?: boolean } = $props()
</script>

<svg class="ik" viewBox="0 0 24 24" aria-hidden="true">{@html I[meno]}</svg>{#if slovo && SLOVA[meno]}<span class="skryte">{SLOVA[meno]}</span>{/if}
