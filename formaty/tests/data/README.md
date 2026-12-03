# Skúšobné súbory formátov

Malé súbory vytvorené **cudzími kodérmi** – len ako dáta pre skúšky a semienka fuzzera, nie kód.
Zapísané v `zdroje.json`. Naše dekodéry ich musia prečítať rovnako ako referenčná knižnica
(odtlačky výsledkov sú v `formaty/tests/subory.rs`).

| Súbory | Vytvoril | Licencia nástroja |
|---|---|---|
| `bezstratovy_*.jxl` | libjxl 0.13 (cez imagecodecs), bezstratový režim, úsilie 1, 2, 7, 9; `bezstratovy_zaplaty` – „snímka obrazovky“ so záplatami | BSD-3-Clause |
| `stratovy_*.jxl` | libjxl 0.13 (cez imagecodecs), stratový režim VarDCT, vzdialenosť 1, 1,5, 2, 5, 12; `stratovy_zaplaty` – záplaty, úsilie 9; `stratovy_jpeg420` – bezstratovo prekódovaný JPEG 4:2:0 (JPEG z Pillow) | BSD-3-Clause |
| `stratovy_*.png` | výstup dekodéra libjxl pre `stratovy_*.jxl` (referencia, odchýlka najviac 1) | BSD-3-Clause |
| `bezstratovy_*.webp` | libwebp 1.6.0 (cez Pillow), bezstratový režim (VP8L), metóda 0, 4 a 6; paleta s 2, 4, 16 a 200 farbami, priehľadnosť, kontajner VP8X s ICC a Exif – vyrába `nastroje/webp_skusobne.py` (vypíše aj CRC-32 výstupu libwebp) | BSD-3-Clause |
| `stratovy_*.webp` | libwebp 1.6.0 (cez Pillow), stratový režim (VP8), kvalita 10–100, metódy 0–6, priehľadnosť ALPH bez kompresie aj s ňou a s vodorovným filtrom; CRC-32 rovín YUV(A) z dekodéra FFmpeg (rozhodca) – `nastroje/webp_skusobne.py` | BSD-3-Clause |

## Regresné vstupy (`regresia/`)

| Súbor | Pôvod | Skúška |
|---|---|---|
| `jxl_65tb_semienko2.jxl` | pozmenený súbor z dlhého fuzzera JPEG XL (semienko 2, beh CI 45482947475, commit d1b0a5b) – čítačka chcela vyhradiť 65 TB | `fuzzer.rs` → `regresne_vstupy` |
