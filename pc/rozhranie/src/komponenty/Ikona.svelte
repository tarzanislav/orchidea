<script module lang="ts">
  const I = {
    domov: '<path d="M4 11.2 12 4.5l8 6.7V19a1.5 1.5 0 0 1-1.5 1.5H15v-5.5H9v5.5H5.500A1.5 1.500 0 0 1 4 19z"/>',
    ziva: '<rect x="3" y="6.500" width="18" height="12.500" rx="2.500"/><path d="m8.500 3 3.500 3.500L15.500 3M10.300 10v5.500l4.700-2.750z"/>',
    program: '<rect x="3.500" y="4.500" width="17" height="15.500" rx="2.500"/><path d="M3.500 9.500h17M8 4.500V20M11 13h6M11 16.500h4"/>',
    film: '<rect x="3.500" y="4.500" width="17" height="15" rx="2.500"/><path d="M8 4.500v15M16 4.500v15M3.500 9.500H8M3.500 14.500H8M16 9.500h4.500M16 14.500h4.500"/>',
    serial: '<rect x="3.500" y="8.500" width="17" height="11.500" rx="2.500"/><path d="M6 5.500h12M8.500 2.800h7"/>',
    hudba: '<circle cx="7.500" cy="17" r="3"/><circle cx="17" cy="15" r="3"/><path d="M10.500 17V6l9.500-2v11"/>',
    radio: '<rect x="3.500" y="8.500" width="17" height="11.500" rx="2.500"/><path d="m6 8.500 11-5M13.500 12.500h4M13.500 16h4"/><circle cx="8.500" cy="14.200" r="2.300"/>',
    stiahnut: '<path d="M12 4v11m-4.500-4.200L12 15.300l4.500-4.500M4.500 19.500h15"/>',
    nastavenia: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9M4 12h3M11 12h9" opacity="0"/><path d="M4 7.500h8M17 7.500h3M4 16.500h3M12 16.500h8"/><circle cx="14.500" cy="7.500" r="2.500"/><circle cx="9.500" cy="16.500" r="2.500"/>',
    hladat: '<circle cx="11" cy="11" r="6.500"/><path d="m16 16 4.500 4.500"/>',
    hrat: '<path d="M8 5.200v13.600a.8.8 0 0 0 1.200.7l10.600-6.800a.8.8 0 0 0 0-1.400L9.200 4.500A.8.8 0 0 0 8 5.200z" fill="currentColor" stroke="none"/>',
    pauza: '<path d="M7 5h3.500v14H7zM13.500 5H17v14h-3.500z" fill="currentColor" stroke="none"/>',
    dopredu: '<path d="M6 5.500v13l9-6.500zM18 5.500v13"/>',
    dozadu: '<path d="M18 5.500v13L9 12zM6 5.500v13"/>',
    plus10: '<path d="M19.500 12a7.500 7.500 0 1 1-2.700-5.700M19.500 3.500v4h-4"/>',
    minus10: '<path d="M4.500 12a7.500 7.500 0 1 0 2.700-5.700M4.500 3.500v4h4"/>',
    zvuk: '<path d="M4 9.500v5h3.500L12 18.500v-13L7.500 9.500zM15.500 9a4.200 4.200 0 0 1 0 6M18 6.500a7.800 7.800 0 0 1 0 11"/>',
    titulky: '<rect x="3" y="5" width="18" height="14" rx="2.500"/><path d="M6.500 11.500h4M13 11.500h4.500M6.500 15h7M16 15h1.500"/>',
    cela: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
    mensie: '<rect x="3" y="4.500" width="18" height="15" rx="2.500"/><rect x="12" y="11.500" width="6.500" height="5" rx="1" fill="currentColor"/>',
    hviezda: '<path d="m12 3.800 2.500 5.300 5.800.7-4.300 4 1.100 5.700-5.100-2.800-5.100 2.800L8 13.800l-4.300-4 5.800-.7z"/>',
    plna: '<path d="m12 3.800 2.500 5.300 5.800.7-4.300 4 1.100 5.700-5.100-2.800-5.100 2.800L8 13.800l-4.300-4 5.800-.7z" fill="currentColor"/>',
    zalozka: '<path d="M6.500 4h11v16.500L12 16.500l-5.500 4z"/>',
    zalozkaplna: '<path d="M6.500 4h11v16.500L12 16.500l-5.500 4z" fill="currentColor"/>',
    fajka: '<path d="m5 12.500 4.500 4.500L19 7.500"/>',
    x: '<path d="m6 6 12 12M18 6 6 18"/>',
    vlavo: '<path d="m14.500 5-7 7 7 7"/>',
    vpravo: '<path d="m9.500 5 7 7-7 7"/>',
    dole: '<path d="m5 9 7 7 7-7"/>',
    slnko: '<circle cx="12" cy="12" r="4"/><path d="M12 2.500v2.500M12 19v2.500M2.500 12H5M19 12h2.500M5.300 5.300 7 7M17 17l1.700 1.700M5.300 18.700 7 17M17 7l1.700-1.700"/>',
    mesiac: '<path d="M20 14.500A8.500 8.500 0 1 1 9.500 4a7 7 0 0 0 10.500 10.500z"/>',
    zvonec: '<path d="M6 16.500V11a6 6 0 1 1 12 0v5.500l1.500 2h-15zM10 21h4"/>',
    archiv: '<path d="M4 12a8 8 0 1 0 2.500-5.800M4 3.500v4h4M12 8v4.500l3 2"/>',
    priecinok: '<path d="M3.500 6.500A1.500 1.500 0 0 1 5 5h4.500l2 2.500H19A1.500 1.500 0 0 1 20.500 9v9a1.500 1.500 0 0 1-1.500 1.500H5A1.500 1.500 0 0 1 3.500 18z"/>',
    osoba: '<circle cx="12" cy="8" r="4"/><path d="M4.500 20.500a7.500 7.500 0 0 1 15 0"/>',
    obraz: '<rect x="3" y="4.500" width="18" height="12.500" rx="2"/><path d="M8.500 20.500h7"/>',
    paleta: '<path d="M12 3.500a8.500 8.500 0 1 0 0 17c1.600 0 1.900-1.200 1.300-2.200-.8-1.500.2-2.800 1.700-2.800h2.200a3.300 3.300 0 0 0 3.300-3.300C20.500 7.300 16.700 3.500 12 3.500z"/><circle cx="8" cy="11" r=".9" fill="currentColor"/><circle cx="12" cy="7.800" r=".9" fill="currentColor"/><circle cx="16" cy="10.500" r=".9" fill="currentColor"/>',
    mriezka: '<rect x="4" y="4" width="6.500" height="6.500" rx="1.500"/><rect x="13.500" y="4" width="6.500" height="6.500" rx="1.500"/><rect x="4" y="13.500" width="6.500" height="6.500" rx="1.500"/><rect x="13.500" y="13.500" width="6.500" height="6.500" rx="1.500"/>',
    viac: '<circle cx="5.500" cy="12" r="1.300" fill="currentColor"/><circle cx="12" cy="12" r="1.300" fill="currentColor"/><circle cx="18.500" cy="12" r="1.300" fill="currentColor"/>',
  } as const
  export type MenoIkony = keyof typeof I
</script>

<script lang="ts">
  let { meno, v = 20 }: { meno: MenoIkony; v?: number } = $props()
</script>

<svg width={v} height={v} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html I[meno]}</svg>
