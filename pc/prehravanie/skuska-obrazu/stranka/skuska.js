// SPDX-License-Identifier: Apache-2.0
'use strict';
const volaj = window.__TAURI__.core.invoke;
const karta = document.getElementById('karta');
const lista = document.getElementById('lista');
let casovac = 0;
/** rozdiel hodín motora a stránky v milisekundách */
let posun = 0;

function prvok(meno, text, trieda) {
  const p = document.createElement(meno);
  if (text !== undefined) p.textContent = text;
  if (trieda) p.className = trieda;
  return p;
}

function tlacidlo(text, co, trieda) {
  const t = prvok('button', text, trieda);
  t.onclick = typeof co === 'string' ? () => volaj('povedz', { co }) : co;
  return t;
}

/** Hodiny stránky sa zosúladia s hodinami motora: platí najrýchlejšia z odpovedí. */
async function zosulad() {
  let najlepsia = Infinity;
  for (let i = 0; i < 20; i++) {
    const a = performance.now();
    const motor = await volaj('hodiny');
    const b = performance.now();
    if (b - a < najlepsia) {
      najlepsia = b - a;
      posun = motor - (a + b) / 2;
    }
  }
}

function ukaz(trieda, ...obsah) {
  clearInterval(casovac);
  document.getElementById('kruzok')?.remove();
  lista.hidden = true;
  document.body.className = trieda.includes('plna') ? 'plna' : '';
  karta.className = trieda;
  karta.replaceChildren(...obsah);
}

const kroky = {
  uvod() {
    const kroky = prvok('ol');
    kroky.append(
      prvok('li', 'Zavri ostatné programy a videá.'),
      prvok('li', 'Asi dve minúty budeš klikať na krúžky a odpovieš, či obraz blikol. Okno sa bude samo zmenšovať.'),
      prvok('li', 'Potom nechaj počítač asi 16 minút tak. Skúška dobehne sama.'),
    );
    ukaz('plna', prvok('h1', 'Skúška obrazu'), kroky,
      prvok('p', 'Program nič neposiela ani nesťahuje. Výsledok uloží vedľa seba do súboru.', 'tichy'),
      tlacidlo('Spustiť skúšku', 'zacni'));
  },

  async klik({ cast, casti, kolko, stred, sam }) {
    ukaz('mala', prvok('h1', `Časť ${cast} z ${casti}: klikni na krúžok`),
      prvok('p', 'Pri každom kliknutí sa má okolo obrazu mihnúť žltý rám.'));
    await zosulad();
    let zostava = kolko;
    const k = prvok('button', String(zostava));
    k.id = 'kruzok';
    const premiestni = () => {
      const [x, y] = stred ? [0.5, 0.5] : [0.15 + Math.random() * 0.7, 0.3 + Math.random() * 0.5];
      k.style.left = `calc(${x * 100}vw - 42px)`;
      k.style.top = `calc(${y * 100}vh - 42px)`;
    };
    k.onpointerdown = (e) => {
      volaj('klik', { kedy: e.timeStamp + posun });
      zostava -= 1;
      if (zostava <= 0) {
        clearInterval(casovac);
        k.remove();
      }
      k.textContent = String(zostava);
      premiestni();
    };
    premiestni();
    document.body.append(k);
    if (sam) casovac = setInterval(() => k.onpointerdown(new PointerEvent('pointerdown')), 400);
  },

  okno({ cast, casti }) {
    ukaz('mala', prvok('h1', `Časť ${cast} z ${casti}: pozeraj na obraz`),
      prvok('p', 'Okno sa teraz samo zmenšuje, zväčšuje a prechádza na celú obrazovku. Na nič neklikaj.'));
    lista.hidden = false;
    document.getElementById('stav').textContent = 'Skúšobný obraz';
    document.getElementById('cas').textContent = '';
  },

  otazka() {
    ukaz('', prvok('h1', 'Blikol obraz pri tých zmenách?'),
      prvok('p', 'Myslí sa krátke biele alebo čierne bliknutie cez celý obraz. Tenký čierny okraj pri zväčšovaní nevadí.'),
      tlacidlo('Nie, bol plynulý', 'plynule'), tlacidlo('Áno, blikol', 'bliklo', 'druhe'));
  },

  pokoj({ ako, sekund }) {
    ukaz('plna', prvok('h1', 'Nechaj počítač tak'),
      prvok('p', `Meriam, koľko program berie v pokoji (${ako}). Trvá to asi ${Math.round((sekund + 8) / 10) * 10} sekúnd.`),
      prvok('p', 'Nehýb myšou a nič nespúšťaj. Skúška pokračuje sama.', 'tichy'));
  },

  film({ sekund }) {
    ukaz('');
    lista.hidden = false;
    document.getElementById('stav').textContent = 'Meriam plynulosť, nechaj počítač tak';
    const zaciatok = performance.now();
    const priebeh = document.getElementById('priebeh');
    const cas = document.getElementById('cas');
    const kresli = () => {
      const ubehlo = Math.min((performance.now() - zaciatok) / 1000, sekund);
      priebeh.style.transform = `scaleX(${ubehlo / sekund})`;
      const z = Math.ceil(sekund - ubehlo);
      cas.textContent = `ešte ${Math.floor(z / 60)}:${String(z % 60).padStart(2, '0')}`;
    };
    kresli();
    casovac = setInterval(kresli, 1000);
  },

  koniec({ pokoj, behy, text, subor }) {
    const tabulka = (riadky) => {
      const t = prvok('table');
      for (const r of riadky) {
        const tr = prvok('tr');
        const stav = r.presiel === null ? 'nezmerané' : r.presiel ? 'v poriadku' : 'nevyhovuje';
        tr.append(prvok('td', r.nazov), prvok('td', r.hodnota),
          prvok('td', stav, r.presiel ? 'ano' : 'nie'));
        t.append(tr);
      }
      return t;
    };
    const casti = behy.flatMap((b) => [prvok('h2', `Spôsob ${b.nazov}`), tabulka(b.riadky)]);
    const kopiruj = tlacidlo('Skopírovať výsledok', async () => {
      await navigator.clipboard.writeText(text);
      kopiruj.textContent = 'Skopírované, vlož ho do chatu';
    });
    ukaz('plna siroka', prvok('h1', 'Hotovo, ďakujem'), tabulka([pokoj]), ...casti,
      prvok('p', subor ? `Výsledok je aj v súbore ${subor}` : 'Súbor s výsledkom sa nepodarilo uložiť, skopíruj ho.', 'tichy'),
      kopiruj, tlacidlo('Zavrieť', 'zavri', 'druhe'));
  },
};

window.krok = (meno, udaje) => kroky[meno]?.(udaje);

addEventListener('keydown', (e) => {
  if (e.key === 'F11') {
    e.preventDefault();
    volaj('povedz', { co: 'cela' });
  }
});
addEventListener('contextmenu', (e) => e.preventDefault());

volaj('povedz', { co: 'pripravena' });
