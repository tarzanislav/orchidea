/* Vlastné kresby namiesto plagátov – pre návrh a skúšky (skutočné plagáty dá Kinovna a IPTV).
 * Každá scéna je krajina 1600 × 900 s hlavným motívom v strednej tretine, aby fungovala na výšku aj na šírku. */

export type Scena = 'majak' | 'hory' | 'mesto' | 'les' | 'vlak' | 'orbita' | 'pole' | 'lad' | 'duny' | 'most' | 'kvet' | 'dazd'
/** obloha hore, obloha dole, svetlo, vzdialená vrstva, stredná vrstva, popredie */
export type Paleta = [string, string, string, string, string, string]

let poradie = 0
function nahoda(semienko: number) {
  let s = semienko * 9301 + 49297
  return () => ((s = (s * 9301 + 49297) % 233280) / 233280)
}
const hreben = (y: number, v: number, n: number, r: () => number) => {
  const b: string[] = []
  for (let i = 0; i <= n; i++) b.push(`${Math.round((1600 / n) * i)},${Math.round(y - (i % 2 ? v : v * 0.25) * (0.45 + r() * 0.75))}`)
  return `<polygon points="0,900 ${b.join(' ')} 1600,900"`
}
const vlny = (y: number, a: number, d: number, f = 0) => {
  let p = `M0 ${y}`
  for (let x = 0; x < 1600; x += d) p += ` q${d / 4} ${-a} ${d / 2} ${f} t${d / 2} ${-f}`
  return `${p} V900 H0Z`
}
const strom = (x: number, y: number, h: number) =>
  `<path d="M${x} ${y - h} l${h * 0.17} ${h * 0.4} h-${h * 0.07} l${h * 0.13} ${h * 0.3} h-${h * 0.07} l${h * 0.13} ${h * 0.3} h-${h * 0.58} l${h * 0.13} -${h * 0.3} h-${h * 0.07} l${h * 0.13} -${h * 0.3} h-${h * 0.07}z"/>`

export function kresli(scena: Scena, p: Paleta, semienko = 1): string {
  const id = `s${++poradie}`
  const r = nahoda(semienko)
  const [h, d, sv, da, st, po] = p
  const defs = `<defs><linearGradient id="${id}o" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${h}"/><stop offset="1" stop-color="${d}"/></linearGradient>
<radialGradient id="${id}z"><stop stop-color="${sv}"/><stop offset=".28" stop-color="${sv}" stop-opacity=".45"/><stop offset="1" stop-color="${sv}" stop-opacity="0"/></radialGradient>
<linearGradient id="${id}h" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${d}" stop-opacity="0"/><stop offset="1" stop-color="${d}" stop-opacity=".85"/></linearGradient></defs>`
  const obloha = `<rect width="1600" height="900" fill="url(#${id}o)"/>`
  const ziara = (x: number, y: number, R: number, o = 1) => `<circle cx="${x}" cy="${y}" r="${R}" fill="url(#${id}z)" opacity="${o}"/>`
  const hmla = (y: number, v: number) => `<rect y="${y}" width="1600" height="${v}" fill="url(#${id}h)"/>`
  const hviezdy = (n: number, y: number) => {
    let t = ''
    for (let i = 0; i < n; i++) t += `<circle cx="${Math.round(r() * 1600)}" cy="${Math.round(r() * y)}" r="${(0.8 + r() * 1.9).toFixed(1)}" opacity="${(0.35 + r() * 0.65).toFixed(2)}"/>`
    return `<g fill="#fff">${t}</g>`
  }
  let t = ''
  switch (scena) {
    case 'majak':
      t = `${obloha}${hviezdy(70, 420)}${ziara(842, 330, 420, 0.9)}
<path d="M842 330 L-60 120 V270Z" fill="${sv}" opacity=".22"/><path d="M842 330 L1660 190 V400Z" fill="${sv}" opacity=".3"/>
<path d="${vlny(610, 10, 200)}" fill="${da}"/><path d="${vlny(690, 14, 260)}" fill="${st}"/>
<path d="M620 760 q60 -130 190 -140 q170 0 260 150z" fill="${po}"/>
<path d="M806 640 L822 366 h40 l16 274z" fill="${sv}"/><path d="M812 540 l3 -52 h54 l3 52z M819 430 l2 -42 h42 l2 42z" fill="${po}" opacity=".85"/>
<rect x="812" y="352" width="60" height="14" rx="3" fill="${po}"/><rect x="824" y="312" width="36" height="40" fill="#fff"/><path d="M816 312 q26 -40 52 0z" fill="${po}"/>
<path d="${vlny(800, 18, 320)}" fill="${po}"/>`
      break
    case 'hory':
      t = `${obloha}${ziara(800, 330, 400)}<circle cx="800" cy="330" r="92" fill="${sv}"/>
${hreben(520, 190, 10, r)} fill="${da}"/>${hmla(430, 170)}${hreben(650, 230, 8, r)} fill="${st}"/>${hmla(600, 160)}
${hreben(790, 130, 14, r)} fill="${po}"/><g fill="${po}">${Array.from({ length: 26 }, (_, i) => strom(i * 64 + r() * 30, 880, 90 + r() * 120)).join('')}</g>`
      break
    case 'mesto': {
      const domy = (y: number, f: string, sirka: number, okna: number) => {
        let s = ''
        for (let x = -20; x < 1600; ) {
          const w = sirka * (0.7 + r() * 0.8), v = y * (0.55 + r() * 0.75)
          s += `<rect x="${x.toFixed(0)}" y="${(900 - v).toFixed(0)}" width="${w.toFixed(0)}" height="${v.toFixed(0)}" fill="${f}"/>`
          if (okna) for (let oy = 900 - v + 22; oy < 860; oy += 34) for (let ox = x + 14; ox < x + w - 16; ox += 26) if (r() < okna) s += `<rect x="${ox.toFixed(0)}" y="${oy.toFixed(0)}" width="11" height="16" fill="${sv}" opacity="${(0.4 + r() * 0.6).toFixed(2)}"/>`
          x += w + 4
        }
        return s
      }
      t = `${obloha}${ziara(800, 620, 620, 0.85)}${domy(470, da, 90, 0)}${hmla(420, 300)}${domy(400, st, 120, 0.28)}${domy(210, po, 150, 0.4)}
<path d="M780 900 V330 l22 -120 22 120 V900z" fill="${po}"/><circle cx="802" cy="204" r="7" fill="${sv}"/>`
      break
    }
    case 'les': {
      const kmene = (n: number, w: number, f: string, o: number) => `<g fill="${f}" opacity="${o}">${Array.from({ length: n }, (_, i) => { const x = (1600 / n) * i + r() * 60; return Math.abs(x - 800) < 120 && w > 30 ? '' : `<path d="M${x.toFixed(0)} -10 h${w} l${w * 0.35} 920 h-${w * 1.7}z"/>` }).join('')}</g>`
      t = `${obloha}${ziara(800, 420, 460)}${kmene(30, 14, da, 0.7)}${hmla(300, 420)}${kmene(18, 28, st, 1)}<path d="M0 760 Q800 690 1600 770 V900 H0Z" fill="${st}"/>${kmene(9, 62, po, 1)}
<path d="M0 840 Q800 780 1600 850 V900 H0Z" fill="${po}"/><path d="M786 742 q-4 -62 14 -64 q18 2 14 64z" fill="${po}"/><circle cx="800" cy="668" r="12" fill="${po}"/>`
      break
    }
    case 'vlak':
      t = `${obloha}${ziara(1010, 300, 360)}<circle cx="1010" cy="300" r="64" fill="${sv}"/>${hreben(560, 210, 9, r)} fill="${da}"/>${hmla(460, 200)}${hreben(720, 160, 11, r)} fill="${st}"/>
<g fill="${po}"><rect y="560" width="1600" height="26"/>${Array.from({ length: 11 }, (_, i) => `<path d="M${i * 160 - 20} 586 h36 v320 h-36z"/><path d="M${i * 160 + 16} 586 h124 v26 a62 62 0 0 0 -124 0z"/>`).join('')}</g>
<g><path d="M470 560 v-60 q4 -22 40 -24 h620 v84z" fill="${sv}"/><g fill="${po}">${Array.from({ length: 14 }, (_, i) => `<rect x="${540 + i * 42}" y="492" width="28" height="28" rx="4"/>`).join('')}<path d="M480 520 v-16 q4 -10 24 -12 h16 v28z"/><rect x="470" y="536" width="660" height="7"/></g></g>`
      break
    case 'orbita':
      t = `${obloha}${hviezdy(170, 900)}${ziara(800, 470, 560, 0.55)}<circle cx="800" cy="470" r="236" fill="${st}"/>
<path d="M800 234 a236 236 0 0 1 0 472 a300 236 0 0 0 0 -472z" fill="${po}" opacity=".7"/><path d="M572 408 q228 60 452 -20 M566 500 q230 70 464 -10" stroke="${da}" stroke-width="16" fill="none" opacity=".6"/>
<g fill="none" stroke="${sv}"><path d="M566 520 C330 640 380 700 800 580 C1240 450 1270 350 1030 402" stroke-width="13" opacity=".9"/><path d="M560 545 C300 690 380 740 810 608 C1290 460 1330 320 1034 380" stroke-width="4" opacity=".6"/></g>
<circle cx="1120" cy="236" r="26" fill="${sv}"/>`
      break
    case 'pole':
      t = `${obloha}${ziara(800, 540, 540)}<circle cx="800" cy="540" r="112" fill="${sv}"/>${hreben(570, 60, 8, r)} fill="${da}"/><path d="M0 600 H1600 V900 H0Z" fill="${st}"/>
<g stroke="${po}" stroke-width="10" opacity=".55">${Array.from({ length: 23 }, (_, i) => `<path d="M${640 + i * 14.5} 602 L${-1500 + i * 210} 900"/>`).join('')}</g>
<g fill="${po}"><path d="M740 612 v-62 l52 -40 52 40 v62z"/><rect x="820" y="506" width="14" height="30"/><path d="M930 612 v-60 h10 v60z"/><circle cx="935" cy="530" r="46"/><circle cx="966" cy="548" r="30"/></g><rect x="782" y="566" width="20" height="24" fill="${sv}"/>`
      break
    case 'lad':
      t = `${obloha}${ziara(800, 210, 460, 0.7)}<rect y="400" width="1600" height="500" fill="${st}"/><path d="M640 400 L712 262 L770 300 L828 196 L902 330 L960 400z" fill="#fff"/><path d="M828 196 L902 330 L960 400 H842z" fill="${sv}" opacity=".75"/>
<path d="M600 404 H1000 L948 610 L858 802 L770 740 L664 596z" fill="${sv}" opacity=".5"/><path d="M842 404 H1000 L948 610 L858 802z" fill="${da}" opacity=".7"/>
<path d="M0 400 H1600" stroke="#fff" stroke-width="5" opacity=".7"/><path d="M1180 396 h92 l-16 18 h-58z M1218 396 v-46 l40 40z" fill="${po}"/><rect y="640" width="1600" height="260" fill="${po}" opacity=".45"/>`
      break
    case 'duny':
      t = `${obloha}<circle cx="860" cy="340" r="190" fill="${sv}"/>${ziara(860, 340, 520, 0.7)}<path d="M0 560 Q420 440 820 560 T1600 520 V900 H0Z" fill="${da}"/><path d="M0 700 Q300 540 760 660 Q1160 760 1600 600 V900 H0Z" fill="${st}"/><path d="M760 660 Q1160 760 1600 600 V760 Q1160 830 760 660z" fill="${po}" opacity=".35"/><path d="M0 820 Q520 660 1000 800 T1600 790 V900 H0Z" fill="${po}"/>
<g fill="${po}">${[0, 1, 2, 3].map((i) => `<path d="M${662 + i * 62} ${628 + i * 5} q-2 -44 9 -46 q11 2 9 46z"/><circle cx="${671 + i * 62}" cy="${575 + i * 5}" r="8"/>`).join('')}</g>`
      break
    case 'most':
      t = `${obloha}${ziara(800, 380, 520, 0.8)}${hreben(600, 120, 10, r)} fill="${da}"/><g fill="none" stroke="${st}" stroke-width="9"><path d="M-100 640 Q300 660 500 250 Q800 760 1100 250 Q1300 660 1700 640"/>${Array.from({ length: 19 }, (_, i) => { const x = 530 + i * 30, u = (x - 800) / 300; return `<path stroke-width="3" d="M${x} ${505 - 255 * (1 - u * u) + 255 - 0} V650" opacity=".8"/>` }).join('')}</g>
<g fill="${st}"><rect x="484" y="230" width="32" height="560"/><rect x="1084" y="230" width="32" height="560"/><rect y="640" width="1600" height="20"/></g>${hmla(560, 260)}<rect y="800" width="1600" height="100" fill="${po}"/><path d="${vlny(790, 9, 180)}" fill="${po}"/>`
      break
    case 'kvet': {
      const list = (u: number, R: number, w: number, f: string, o = 1) => `<path transform="rotate(${u} 800 440)" d="M800 440 C${800 - w} ${440 - R * 0.45} ${800 - w * 0.8} ${440 - R} 800 ${440 - R} C${800 + w * 0.8} ${440 - R} ${800 + w} ${440 - R * 0.45} 800 440Z" fill="${f}" opacity="${o}"/>`
      t = `${obloha}${ziara(800, 440, 640, 0.6)}${list(145, 330, 120, da)}${list(215, 330, 120, da)}${list(0, 340, 130, da)}${list(74, 370, 230, st)}${list(286, 370, 230, st)}
<g stroke="${po}" stroke-width="3" fill="none" opacity=".35">${[-3, -2, -1, 0, 1, 2, 3].map((i) => `<path d="M800 440 q${170} ${-60 + i * 26} ${300} ${-70 + i * 44}"/><path d="M800 440 q${-170} ${-60 + i * 26} ${-300} ${-70 + i * 44}"/>`).join('')}</g>
<path d="M800 430 q-90 20 -84 92 q30 46 62 24 q-8 56 22 72 q30 -16 22 -72 q32 22 62 -24 q6 -72 -84 -92z" fill="${po}"/><circle cx="800" cy="436" r="26" fill="${sv}"/><circle cx="800" cy="478" r="13" fill="${sv}"/>`
      break
    }
    case 'dazd':
      t = `${obloha}${ziara(800, 300, 340, 0.9)}<g fill="${st}">${Array.from({ length: 5 }, (_, i) => `<rect x="${i * 360 - 60}" y="${120 + r() * 120}" width="300" height="800"/>`).join('')}</g><path d="M560 900 L740 420 H860 L1040 900z" fill="${da}"/>
<g stroke="${sv}" stroke-width="3" opacity=".4">${Array.from({ length: 90 }, () => { const x = r() * 1700, y = r() * 900; return `<path d="M${x.toFixed(0)} ${y.toFixed(0)} l-14 58"/>` }).join('')}</g>
<g fill="${po}"><path d="M690 520 q110 -140 220 0 q-36 -18 -55 0 q-28 -18 -55 0 q-28 -18 -55 0 q-20 -18 -55 0z"/><rect x="797" y="420" width="6" height="210"/><path d="M764 780 q-10 -210 36 -214 q46 4 36 214z"/><circle cx="800" cy="556" r="24"/></g><rect y="780" width="1600" height="120" fill="${po}"/><ellipse cx="800" cy="800" rx="240" ry="14" fill="${sv}" opacity=".5"/>`
      break
  }
  return `<svg viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice" aria-hidden="true" width="100%" height="100%">${defs}${t}</svg>`
}
