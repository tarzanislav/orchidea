/** Nález kontroly počítača. Texty aj to, kam tlačidlo vedie, určuje motor. */
export interface Nalez { id: string; nadpis: string; veta: string; /** ukázať samo */ upozornit: boolean; tlacidlo: string | null; /** druhá možnosť */ inak: string | null }
export type OtvorNalez = (n: Nalez, inak: boolean) => void
