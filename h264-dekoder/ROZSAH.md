# Rozsah dekodéra H.264 („plot“)

Technický dokument: **čo dekodér H.264 projektu ORCHIDEA robí a čo vedome nerobí.**
Platí pre softvérový dekodér (`h264-dekoder`), rozbor toku (`h264`) aj pre cestu cez hardvérový dekodér
krabičiek (prehrávač v `sklenik/klic`). Rozhodnutie vlastníka z 18. 12. 2026 (H322).

## 1. Čo dekodér robí

Jadro normy **ITU-T H.264 vo vydaní 03/2005**:

- profily **Baseline (66), Main (77) a High (100)**;
- **8 bitov** na vzorku jasu aj farby;
- vzorkovanie farby **4:2:0** (`chroma_format_idc` 1);
- nástroje týchto profilov: rezy I, P a B, CAVLC a CABAC, transformácie 4 × 4 a 8 × 8, matice kvantovania,
  vážená a priama predikcia, odblokovací filter.

Profil Extended (88) sa prijme len vtedy, keď tok sám hlási zhodu s profilom Baseline alebo Main
(`constraint_set0_flag` alebo `constraint_set1_flag`, príloha A.2).

## 2. Čo dekodér vedome nerobí

| Časť normy | Čo sa s ňou stane |
|---|---|
| **Správy SEI** (príloha D, jednotka NAL typu 6) | Obsah sa **nečíta nikde**. Prehrávač jednotky typu 6 z toku odstráni ešte pred dekodérom (hardvérovým aj softvérovým). Softvérový dekodér z takej jednotky použije len prvý bajt – typ jednotky ako hranicu prístupovej jednotky (7.4.1.2.3). |
| **VUI** (príloha E) – opis farieb | Prijmú sa len hodnoty, ktoré sú v tabuľkách E-3, E-4 a E-5 **vydania 03/2005**: základné farby 1, 2, 4 – 8; prenosová krivka 1, 2, 4 – 10; matica 0 – 2, 4 – 8. Každá iná hodnota (napr. krivka 16 – PQ, 18 – HLG, farby 9) znamená **tok mimo rozsahu**. |
| **Jednotky NAL typov 14 – 18 a 20 – 23** | Vo vydaní 03/2005 rezervované; neskôr ich použili škálovateľné kódovanie, viac pohľadov a 3D (prílohy G, H a ďalšie). Tok s nimi je **mimo rozsahu**. |
| **Profily mimo 66, 77, 100** (110, 122, 244, 44, 83, 86, 118, 128, 138 …) | **Mimo rozsahu.** |
| **Viac ako 8 bitov**, vzorkovanie **4:0:0, 4:2:2, 4:4:4** | **Mimo rozsahu.** |

Pri neistote platí prísnejší výklad: hodnota, ktorú vydanie 03/2005 nepozná, sa neprijme.

## 3. Čo sa stane s tokom mimo rozsahu

- Softvérový dekodér vráti chybu `Chyba::MimoRozsahu` a **nevydá žiadny obraz** (ani čierny). Sekvenčná sada mimo
  rozsahu sa neuloží, takže rezy, ktoré na ňu ukazujú, sa nedekódujú.
- Prehrávač takýto tok do dekodéra **vôbec nepošle**. Rozhodne už z konfigurácie kodeku v kontajneri, inak pri
  prvej sekvenčnej sade v toku. Film skončí riadnou chybou – nie pádom ani čiernym obrazom.
- Pri filme zo servera sa na TV ukáže okno s dôvodom a **ponukou inej verzie** filmu. Verzia, ktorú prehrávač
  odmietol, sa v tom istom behu už sama nevyberie.
- Verzie, pri ktorých server hlási profil mimo rozsahu alebo HDR, sa označia ako neprehrateľné už v zozname verzií.

## 4. Prečo to obraz nemení

Podľa normy (D.1 a E.1) správy SEI a údaje VUI **nie sú potrebné na výpočet hodnôt vzoriek** – slúžia na
zobrazenie, časovanie a zhodu výstupu. Skúška `h322_sei_bitovo_bez_vplyvu` to overuje: tok so SEI a ten istý tok
bez SEI dávajú bitovo rovnaký výstup; SEI s nezmyselným obsahom výstup nezmení.

Dôsledky, ktoré vedome prijímame:

- **Bod obnovy** (správa SEI „recovery point“) sa nepozná. Prehrávanie začína na obraze IDR alebo na obraze I,
  ktorý označil kontajner; pri prúde MPEG-TS na obraze I, pred ktorým je v prístupovej jednotke jednotka SEI
  (rozhoduje len typ jednotky, nie jej obsah).
- Časovanie obrazov z SEI (`pic_timing`) sa nepoužíva – čas určuje kontajner.
- Skryté titulky a ďalšie používateľské údaje v SEI sa nečítajú.
- Film H.264 s HDR, s 10 bitmi alebo 3D sa neprehrá – ponúkne sa iná verzia.

## 5. Kde je to v kóde a ako sa to overuje

| Čo | Kde |
|---|---|
| Pravidlá rozsahu (profil, bity, 4:2:0, VUI, typy NAL), odstránenie SEI | `h264/src/rozsah.rs` |
| Softvérový dekodér – kontrola pri každej jednotke NAL a sade | `h264-dekoder/src/dekoder.rs` (`Dekoder::spracuj`) |
| Prehrávač – plot pred hardvérovým aj softvérovým dekodérom, riadky denníka | `sklenik/klic/src/rozsah_h264.rs` |
| Okno s ponukou inej verzie | `sklenik/klic/src/s3.rs`, `tv/src/s3/detail.rs` |

Riadok denníka pri štarte a na konci každého filmu H.264:

```
FILM_H264_ROZSAH cast=start vydanie=2005 zdroj=… profil=100 … vui=1/1/1 vui_ok=ano sei_preskocene=N … vysledok=ok
```

Pri toku mimo rozsahu `vysledok=mimo dovod=…` (napr. `profil_110`, `vui_prenos_16`, `nal_20`).

Skúšky: `h264/src/rozsah.rs` (pravidlá), `h264-dekoder/src/skusky.rs` (`h322_sei_bitovo_bez_vplyvu`,
`h322_mimo_rozsahu`), `sklenik/klic/src/rozsah_h264.rs`, `tv/tests/s3_detail.rs` (`h322_h264_mimo_rozsahu_dovod`)
a zhoda s referenčnými tokmi normy (H.264.1) v CI.

## 6. Čo tento dokument nie je

Je to opis technického rozsahu dekodéra. Nie je to právne posúdenie.
