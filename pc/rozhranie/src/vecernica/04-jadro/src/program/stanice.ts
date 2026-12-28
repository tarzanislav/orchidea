// SPDX-License-Identifier: Apache-2.0
/** Krajina a poradie staníc pre čitateľov z Večernice. Trvalé označenie stanice doplní motor ORCHIDEY. */
import type { Poradie, Stanica } from '../../../03-data/schema/program.ts'

/** Podľa id, ktoré vznikne z názvu. Medzinárodné stanice s českým dabingom krajinu nemajú. */
const KRAJINY: [RegExp, string, Poradie][] = [
  [/^(?:jednotka|dvojka|stvr\w*|jojko|joj\w*|cs(?:film|history|mystery)|ta3|tvlux)$/, 'SK', 1],
  [/^(?:ct\w*|\w+barrandov|rebel\w*|relax\w*|tvnoe(?:plus)?)$/, 'CZ', 1],
  [/^orf\w*$/, 'AT', 3],
]

export function zaradStanicu(id: string, _nazov: string): { poradie: Poradie; krajina?: string; idStanice?: string } {
  const k = KRAJINY.find(([vzor]) => vzor.test(id))
  return k ? { krajina: k[1], poradie: k[2] } : { poradie: 1 }
}

/** Podľa poradia, v skupine ostane poradie čitateľov. */
export const zoradStanice = (s: Stanica[]): Stanica[] => [...s].sort((a, b) => a.poradie - b.poradie)
