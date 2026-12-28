# Rozhranie ORCHIDEY (druhý produkt)

Rozhranie multimediálneho balíka ORCHIDEA pre silnejšie zostavy – najprv Windows, potom Linux a Android, neskôr
ďalšie. Je napísané raz (Svelte, TypeScript, CSS) a pobeží v okne programu aj v prehliadači.

**Stav: klikací návrh na schválenie.** Údaje v `src/lib/udaje.ts` sú vymyslené (filmy, stanice, hudba aj rádiá),
obrázky kreslí `src/lib/scena.ts`. Prehrávanie, účty ani sťahovanie ešte nie sú pripojené k motoru.

## Pravidlá

- Rozhranie je len klient motora: žiadne heslá, tokeny, adresy zdrojov ani dáta videa a zvuku v JavaScripte.
- Cudzie knižnice sú povolené len tu (výnimka vlastníka z 28. 12. 2026); motor a krabičky ostávajú z vlastného kódu.
- Žiadna závislosť od obrazoviek televíznych krabičiek (`tv`, `sklenik`) ani od pojmov diaľkového ovládača.
- Všetky farby sú v `src/styly/tokeny.css`: vzhľad je päť čísel, deň aj noc sa z nich počítajú.
- Priebeh sťahovania je kvet, ktorý sa otvára (`src/komponenty/Kvet.svelte`) – jediná ozdoba programu.

## Spustenie

```
npm ci --ignore-scripts
npm run dev      # vývoj v prehliadači
npm run check    # kontrola typov
npm run build    # výsledok v dist/
```

Písma Red Hat Display a Red Hat Text sú pod licenciou SIL OFL 1.1.
