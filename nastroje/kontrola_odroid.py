#!/usr/bin/env python3
"""Kontrola karty SKLENÍKA pre dosky Amlogic S905X3: Odroid C4 (R88) a X96 Max Plus (R117).

Ani jedna doska sa v emulátore spustiť nedá, preto táto kontrola overí všetko, čo sa overiť dá bez dosky:
  - zavádzač (U-Boot podpísaný nástrojom Amlogic) je na karte presne tam, kde ho hľadá procesor S905X3:
    prvých 440 bajtov 1. sektora a od 2. sektora ďalej, a celý sa zmestí pred oddiel (4 MiB),
  - tabuľka oddielov zostala nedotknutá (Raspberry Pi aj Windows kartu prečítajú ako predtým),
  - oddiel je označený ako zavádzací (U-Boot hľadá extlinux/extlinux.conf na takom oddiele),
  - extlinux.conf ukazuje na súbory, ktoré na karte sú (popis hardvéru podľa fdtfile každého zavádzača),
  - jadro je 64-bitové (Image pre ARM64) a popisy hardvéru sú naozaj pre Odroid C4 a krabičku X96,
  - X96 Max Plus: skripty pôvodného zavádzača krabičky sú platné obrazy U-Boot (typ skript, kontrolné
    súčty sedia) a spúšťajú náš u-boot.ext; ten nikdy nezapisuje nastavenie a hľadá správny popis hardvéru,
  - H266: vyhradené oblasti pamäte (záznamník pádov) sa neprekrývajú s jadrom ani so systémom v pamäti – ani na
    0x13000000, ani v posledných 256 MiB pod 1 GiB, kam ho zavádzač pred štartom jadra presunie.

Použitie: python3 nastroje/kontrola_odroid.py <obraz karty> <u-boot.bin.sd.bin> <priečinok zavádzacieho oddielu>
Len štandardná knižnica Pythonu.
"""

import struct
import sys
import zlib
from pathlib import Path

ODDIEL_OD = 8192  # sektor, kde začína oddiel (4 MiB)


def nacitaj_extlinux(cesta: Path) -> dict:
    """Vráti kľúče LINUX, INITRD, FDT, APPEND prvého záznamu LABEL."""
    hodnoty = {}
    v_zazname = False
    for riadok in cesta.read_text(encoding="ascii").splitlines():
        riadok = riadok.strip()
        if not riadok or riadok.startswith("#"):
            continue
        kluc, _, hodnota = riadok.partition(" ")
        kluc = kluc.upper()
        if kluc == "LABEL":
            if v_zazname:
                break
            v_zazname = True
        elif v_zazname and kluc in {"LINUX", "KERNEL", "INITRD", "FDT", "FDTDIR", "APPEND"}:
            hodnoty[kluc] = hodnota.strip()
    return hodnoty


def vlastnost_korena_dtb(dtb: bytes, meno: str) -> bytes | None:
    """Prečíta vlastnosť koreňového uzla z popisu hardvéru (formát FDT)."""
    magic, _, struct_od, retazce_od = struct.unpack_from(">IIII", dtb, 0)
    if magic != 0xD00DFEED:
        return None
    i = struct_od
    hlbka = 0
    while i < len(dtb):
        (token,) = struct.unpack_from(">I", dtb, i)
        i += 4
        if token == 1:  # začiatok uzla
            koniec = dtb.index(b"\0", i)
            i = (koniec + 4) & ~3
            hlbka += 1
        elif token == 2:  # koniec uzla
            hlbka -= 1
        elif token == 3:  # vlastnosť
            dlzka, meno_od = struct.unpack_from(">II", dtb, i)
            i += 8
            hodnota = dtb[i : i + dlzka]
            i = (i + dlzka + 3) & ~3
            m = dtb[retazce_od + meno_od : dtb.index(b"\0", retazce_od + meno_od)].decode()
            if hlbka == 1 and m == meno:
                return hodnota
        elif token == 4:  # nič
            continue
        elif token == 9:  # koniec
            break
    return None


def vlastnosti_uzla(dtb: bytes, meno_uzla: str) -> set:
    """Mená vlastností uzla s daným menom (napr. „mmc@ffe05000“) v popise hardvéru (FDT)."""
    _, _, struct_od, retazce_od = struct.unpack_from(">IIII", dtb, 0)
    i, cesta, vysledok = struct_od, [], set()
    while i < len(dtb):
        (token,) = struct.unpack_from(">I", dtb, i)
        i += 4
        if token == 1:
            koniec = dtb.index(b"\0", i)
            cesta.append(dtb[i:koniec].decode())
            i = (koniec + 4) & ~3
        elif token == 2:
            cesta.pop()
        elif token == 3:
            dlzka, meno_od = struct.unpack_from(">II", dtb, i)
            i = (i + 8 + dlzka + 3) & ~3
            if cesta and cesta[-1] == meno_uzla:
                vysledok.add(dtb[retazce_od + meno_od : dtb.index(b"\0", retazce_od + meno_od)].decode())
        elif token == 9:
            break
    return vysledok


def skript_ubootu(data: bytes) -> tuple[str | None, str]:
    """Overí obraz U-Boot typu skript (mkimage -T script). Vráti (chyba alebo None, text skriptu)."""
    if len(data) < 72:
        return "príliš krátky", ""
    magic, hcrc, _, velkost, _, _, dcrc, _, _, typ, komp = struct.unpack_from(">IIIIIIIBBBB", data, 0)
    if magic != 0x27051956:
        return f"nie je obraz U-Boot (magic {magic:#x})", ""
    hlavicka = bytearray(data[:64])
    hlavicka[4:8] = b"\0\0\0\0"
    if zlib.crc32(hlavicka) != hcrc:
        return "kontrolný súčet hlavičky nesedí", ""
    telo = data[64 : 64 + velkost]
    if len(telo) != velkost or zlib.crc32(telo) != dcrc:
        return "kontrolný súčet obsahu nesedí", ""
    if typ != 6 or komp != 0:
        return f"typ {typ} / kompresia {komp} – čaká sa skript bez kompresie", ""
    # obsah skriptu: dĺžky častí (32 b) ukončené nulou, potom časti
    dlzky, i = [], 0
    while True:
        (d,) = struct.unpack_from(">I", telo, i)
        i += 4
        if d == 0:
            break
        dlzky.append(d)
    return None, telo[i : i + dlzky[0]].decode("ascii", errors="replace") if dlzky else ""


def uzol_vlastnost(dtb: bytes, meno_uzla: str, vlastnost: str) -> bytes | None:
    """Hodnota vlastnosti uzla s daným menom (prvý výskyt)."""
    _, _, struct_od, retazce_od = struct.unpack_from(">IIII", dtb, 0)
    i, cesta = struct_od, []
    while i < len(dtb):
        (token,) = struct.unpack_from(">I", dtb, i)
        i += 4
        if token == 1:
            koniec = dtb.index(b"\0", i)
            cesta.append(dtb[i:koniec].decode())
            i = (koniec + 4) & ~3
        elif token == 2:
            cesta.pop()
        elif token == 3:
            dlzka, meno_od = struct.unpack_from(">II", dtb, i)
            hodnota = dtb[i + 8 : i + 8 + dlzka]
            i = (i + 8 + dlzka + 3) & ~3
            m = dtb[retazce_od + meno_od : dtb.index(b"\0", retazce_od + meno_od)].decode()
            if cesta and cesta[-1] == meno_uzla and m == vlastnost:
                return hodnota
        elif token == 9:
            break
    return None


def rezervovane_oblasti(dtb: bytes) -> list[tuple[str, int, int]]:
    """H266: vyhradené oblasti pamäte z popisu hardvéru – (meno, začiatok, veľkosť) pre /memreserve/ a pre uzly
    /reserved-memory/* s vlastnosťou reg (dve bunky adresy, dve bunky veľkosti)."""
    _, _, struct_od, retazce_od, rezervy_od = struct.unpack_from(">IIIII", dtb, 0)
    oblasti = []
    i = rezervy_od
    while True:
        zac, vel = struct.unpack_from(">QQ", dtb, i)
        i += 16
        if zac == 0 and vel == 0:
            break
        oblasti.append(("/memreserve/", zac, vel))
    i, cesta = struct_od, []
    while i < len(dtb):
        (token,) = struct.unpack_from(">I", dtb, i)
        i += 4
        if token == 1:
            koniec = dtb.index(b"\0", i)
            cesta.append(dtb[i:koniec].decode())
            i = (koniec + 4) & ~3
        elif token == 2:
            cesta.pop()
        elif token == 3:
            dlzka, meno_od = struct.unpack_from(">II", dtb, i)
            hodnota = dtb[i + 8 : i + 8 + dlzka]
            i = (i + 8 + dlzka + 3) & ~3
            m = dtb[retazce_od + meno_od : dtb.index(b"\0", retazce_od + meno_od)].decode()
            if len(cesta) == 3 and cesta[1] == "reserved-memory" and m == "reg" and dlzka % 16 == 0:
                for k in range(0, dlzka, 16):
                    zac, vel = struct.unpack_from(">QQ", hodnota, k)
                    oblasti.append((cesta[2], zac, vel))
        elif token == 9:
            break
    return oblasti


# H266: kam zavádzač U-Boot dá jadro a systém v pamäti (adresy z našich zavádzačov – x96-uboot.config a Odroid C4)
JADRO_OD = 0x08000000  # popis hardvéru 0x08008000, jadro 0x08080000, po presune (zarovnanie 2 MiB) 0x08200000
JADRO_PO_PRESUNE = 0x08200000
SYSTEM_OD = 0x13000000  # ramdisk_addr_r – sem ho zavádzač načíta
KONIEC_1_GIB = 0x40000000  # systém v pamäti a popis hardvéru zavádzač presunie tesne pod túto hranicu (X96 14. 12.)
ZONA_PRESUNU = 256 << 20  # posledných 256 MiB pod 1 GiB musí ostať voľných


def main() -> int:
    obraz = Path(sys.argv[1]).read_bytes()[: (ODDIEL_OD + 1) * 512]
    zavadzac = Path(sys.argv[2]).read_bytes()
    boot = Path(sys.argv[3])
    chyby = []

    def over(podmienka: bool, dobre: str, zle: str) -> None:
        print(f"- ✅ {dobre}" if podmienka else f"- ❌ {zle}")
        if not podmienka:
            chyby.append(zle)

    over(
        len(zavadzac) <= ODDIEL_OD * 512,
        f"zavádzač má {len(zavadzac)} B – zmestí sa pred oddiel (4 MiB)",
        f"zavádzač má {len(zavadzac)} B – nezmestí sa pred oddiel",
    )
    over(
        obraz[:440] == zavadzac[:440] and obraz[512 : len(zavadzac)] == zavadzac[512:],
        "zavádzač je na karte celý a na správnom mieste (1. sektor do 440 B, od 2. sektora)",
        "zavádzač na karte nesedí so súborom",
    )
    over(obraz[510:512] == b"\x55\xaa", "tabuľka oddielov MBR je platná", "chýba podpis tabuľky oddielov")
    zaznam = obraz[446:462]
    zaciatok = struct.unpack_from("<I", zaznam, 8)[0]
    over(
        zaznam[0] == 0x80 and zaznam[4] == 0x0C and zaciatok == ODDIEL_OD,
        "oddiel FAT32 od 4 MiB, označený ako zavádzací",
        f"oddiel nesedí (príznak {zaznam[0]:#x}, typ {zaznam[4]:#x}, začiatok {zaciatok})",
    )
    over(
        all(b == 0 for b in obraz[462:510]),
        "ostatné záznamy tabuľky oddielov sú prázdne",
        "zavádzač prepísal tabuľku oddielov",
    )

    e = nacitaj_extlinux(boot / "extlinux" / "extlinux.conf")
    for kluc in ("LINUX", "INITRD"):
        subor = e.get(kluc, "")
        over(
            bool(subor) and (boot / subor.lstrip("/")).is_file(),
            f"extlinux.conf {kluc} {subor} – súbor na karte je",
            f"extlinux.conf {kluc} {subor or '(chýba)'} – súbor na karte nie je",
        )
    fdtdir = e.get("FDTDIR", "")
    over(
        bool(fdtdir) and "FDT" not in e,
        f"extlinux.conf FDTDIR {fdtdir} – popis hardvéru si vyberie zavádzač podľa svojej dosky",
        "extlinux.conf nemá FDTDIR (alebo má aj pevné FDT)",
    )
    over("rdinit=/init" in e.get("APPEND", ""), "jadro spustí KLÍČ (rdinit=/init)", "chýba rdinit=/init")

    jadro_cesta = boot / e.get("LINUX", "x").lstrip("/")
    if jadro_cesta.is_file():
        hlavicka = jadro_cesta.read_bytes()[:64]
        over(hlavicka[56:60] == b"ARM\x64", "jadro je 64-bitové (Image pre ARM64)", "jadro nie je Image pre ARM64")
        priznaky = struct.unpack_from("<Q", hlavicka, 24)[0]
        over((priznaky >> 1) & 3 == 1, "jadro má stránky 4 kB", "jadro nemá stránky 4 kB")

    def popis(subor: str, kompat_dosky: bytes, model_ma: str, bez_uhs: bool, bez_wifi: bool, strop_sd: bool = True) -> None:
        cesta = boot / fdtdir.lstrip("/") / subor
        if not cesta.is_file():
            over(False, "", f"{fdtdir}/{subor} na karte nie je")
            return
        dtb = cesta.read_bytes()
        model = (vlastnost_korena_dtb(dtb, "model") or b"").rstrip(b"\0").decode(errors="replace")
        kompat = (vlastnost_korena_dtb(dtb, "compatible") or b"").split(b"\0")
        over(
            kompat_dosky in kompat and b"amlogic,sm1" in kompat and model_ma in model,
            f"{subor}: {model} ({kompat_dosky.decode()}, amlogic,sm1)",
            f"{subor} nie je správny popis: {model} {kompat}",
        )
        if bez_uhs:
            sd = vlastnosti_uzla(dtb, "mmc@ffe05000")
            uhs = sorted(v for v in sd if v.startswith("sd-uhs"))
            over(
                bool(sd) and not uhs,
                f"{subor}: SD karta bez rýchlych režimov UHS – reštart zo SD funguje (R96)",
                f"{subor}: SD karta má režimy {uhs or 'uzol chýba'} – reštart zo SD by zamrzol",
            )
            nevym = uzol_vlastnost(dtb, "mmc@ffe05000", "non-removable") is not None
            cd = uzol_vlastnost(dtb, "mmc@ffe05000", "cd-gpios") is not None
            over(
                nevym and not cd,
                f"{subor}: SD karta nevymeniteľná – jadro ju neskúša každú sekundu (R240)",
                f"{subor}: SD karta {'s cd-gpios' if cd else 'vymeniteľná'} – jadro ju skúša každú sekundu (R240)",
            )
        if strop_sd:
            # R238 Odroid C4, H407 X96 Max Plus (popis X96 Air dáva 35 MHz): karta microSD najviac 25 MHz
            hz = uzol_vlastnost(dtb, "mmc@ffe05000", "max-frequency")
            hz = struct.unpack(">I", hz)[0] if hz and len(hz) == 4 else None
            over(
                hz is not None and hz <= 25_000_000,
                f"{subor}: SD karta najviac {hz // 1_000_000 if hz else '?'} MHz – bez chýb CRC (R238, H407)",
                f"{subor}: SD karta až {hz} Hz – pri vyššom takte chyby CRC (R238, H407)",
            )
        if bez_wifi:
            # H419 (DIAGNOSTICKÁ VETVA a-h419-wifi-diag – NEZLUČOVAŤ): slot SDIO ostáva v popise zapnutý, aby jadro
            # prečítalo výrobca:čip; KLÍČ ho po zápise odpojí (R178). Na bežných vetvách platí R112 (disabled).
            stav = uzol_vlastnost(dtb, "mmc@ffe03000", "status")
            over(
                stav in (None, b"okay\0"),
                f"{subor}: slot Wi-Fi SDIO zapnutý – diagnostika čipu (H419)",
                f"{subor}: slot Wi-Fi SDIO vypnutý ({stav!r}) – diagnostika H419 by nič nenašla",
            )

    # H266: X96 Max Plus číta vlastné nastavenie štartu x96.conf (náš u-boot.ext ho hľadá pred extlinux.conf)
    x96 = nacitaj_extlinux(boot / "extlinux" / "x96.conf") if (boot / "extlinux" / "x96.conf").is_file() else {}
    for kluc in ("LINUX", "INITRD"):
        subor = x96.get(kluc, "")
        over(
            bool(subor) and (boot / subor.lstrip("/")).is_file(),
            f"x96.conf {kluc} {subor} – súbor na karte je",
            f"x96.conf {kluc} {subor or '(chýba)'} – súbor na karte nie je",
        )

    # H355: náhradná voľba pre X96 so sieťou 100 Mb/s – na karte vedľa x96.conf; H359: KLÍČ ju raz vyberie sám
    # (čip siete s popisom gbit neodpovedá), inak ju človek premenuje na x96.conf; tie isté súbory a riadok jadra,
    # len pevný popis meson-sm1-x96-air.dtb
    x100 = boot / "extlinux" / "x96-100m.conf"
    if x100.is_file():
        x100m = nacitaj_extlinux(x100)
        for kluc in ("LINUX", "INITRD", "FDT"):
            subor = x100m.get(kluc, "")
            over(
                bool(subor) and (boot / subor.lstrip("/")).is_file(),
                f"x96-100m.conf {kluc} {subor} – súbor na karte je",
                f"x96-100m.conf {kluc} {subor or '(chýba)'} – súbor na karte nie je",
            )
        over(
            x100m.get("FDT") == "/dtb/amlogic/meson-sm1-x96-air.dtb" and "FDTDIR" not in x100m,
            "x96-100m.conf: pevný popis meson-sm1-x96-air.dtb (sieť 100 Mb/s), bez FDTDIR",
            f"x96-100m.conf: popis {x100m.get('FDT', '(chýba)')}, FDTDIR {x100m.get('FDTDIR', '-')}",
        )
        over(
            all(x100m.get(k) == x96.get(k) for k in ("LINUX", "INITRD", "APPEND")),
            "x96-100m.conf: jadro, systém v pamäti a riadok jadra ako x96.conf",
            "x96-100m.conf sa líši od x96.conf (LINUX, INITRD alebo APPEND)",
        )
    else:
        over(False, "", "extlinux/x96-100m.conf na karte nie je (H355 – náhradná voľba X96 100 Mb/s)")

    # H266: vyhradené oblasti pamäte (záznamník pádov R216 a iné) sa nesmú prekryť s jadrom ani so systémom
    # v pamäti – ani tam, kam ho zavádzač načíta (0x13000000), ani tam, kam ho pred štartom jadra presunie (tesne
    # pod 1 GiB). 14. 12. 2026 sa X96 s kartou s väčším systémom v pamäti preto dookola reštartovala.
    systemy = [boot / c.lstrip("/") for c in (e.get("INITRD", ""), x96.get("INITRD", "")) if c]
    najvacsi = max((s.stat().st_size for s in systemy if s.is_file()), default=0)
    velkost_jadra = 0
    if jadro_cesta.is_file():
        velkost_jadra = struct.unpack_from("<Q", jadro_cesta.read_bytes()[:64], 16)[0]
    over(
        0 < najvacsi and najvacsi + (2 << 20) < ZONA_PRESUNU,
        f"systém v pamäti {najvacsi / 2**20:.1f} MiB – s popisom hardvéru sa zmestí do posledných "
        f"{ZONA_PRESUNU >> 20} MiB pod 1 GiB",
        f"systém v pamäti {najvacsi / 2**20:.1f} MiB – nezmestí sa do posledných {ZONA_PRESUNU >> 20} MiB pod 1 GiB",
    )
    zakazane = [
        ("jadro", JADRO_OD, JADRO_PO_PRESUNE + velkost_jadra - JADRO_OD),
        ("systém v pamäti na 0x13000000", SYSTEM_OD, najvacsi),
        (f"posledných {ZONA_PRESUNU >> 20} MiB pod 1 GiB (presunutý systém v pamäti)", KONIEC_1_GIB - ZONA_PRESUNU, ZONA_PRESUNU),
    ]

    def pamat(subor: str) -> None:
        cesta = boot / fdtdir.lstrip("/") / subor
        if not cesta.is_file():
            return
        oblasti = rezervovane_oblasti(cesta.read_bytes())
        over(
            any(m.startswith("ramoops@") for m, _, _ in oblasti),
            f"{subor}: záznamník pádov (R216) je v popise",
            f"{subor}: chýba záznamník pádov (R216)",
        )
        for meno, zac, vel in oblasti:
            stret = [z for z, od, d in zakazane if zac < od + d and od < zac + vel]
            over(
                not stret,
                f"{subor}: {meno} {zac:#x}+{vel:#x} sa neprekrýva s jadrom ani so systémom v pamäti",
                f"{subor}: {meno} {zac:#x}+{vel:#x} sa prekrýva: {', '.join(stret)}",
            )

    for d in ("meson-sm1-odroid-c4.dtb", "meson-sm1-x96-air-gbit.dtb", "meson-sm1-x96-air.dtb"):
        pamat("amlogic/" + d)

    # Odroid C4: fdtfile podľa dosky = amlogic/meson-sm1-odroid-c4.dtb
    popis("amlogic/meson-sm1-odroid-c4.dtb", b"hardkernel,odroid-c4", "ODROID-C4", True, False)
    # X96 Max Plus: fdtfile nášho u-boot.ext = amlogic/meson-sm1-x96-air-gbit.dtb (+ verzia 100 Mb/s)
    popis("amlogic/meson-sm1-x96-air-gbit.dtb", b"amediatech,x96-air-gbit", "X96 Max Plus", False, True)
    popis("amlogic/meson-sm1-x96-air.dtb", b"amediatech,x96-air", "X96 Max Plus (Ethernet 100", False, True)

    # X96 Max Plus – reťaz štartu: pôvodný zavádzač → aml_autoscript (raz) → s905_autoscript → u-boot.ext
    for meno, musi, nesmie in (
        ("aml_autoscript", ["saveenv", "storeboot", "s905_autoscript", "fatload mmc 0", "fatload usb", "upgrade_step 2",
                            # H407: karta 3 pokusy
                            "for i in 1 2 3; do if mmcinfo",
                            # H327: pôvodný bootcmd sa odkladá a bez storeboot sa nič nemení
                            "if printenv storeboot; then setenv bootcmd", "sklenik_povodny_bootcmd", "exit; fi"], []),
        ("s905_autoscript", ["u-boot.ext", "go 0x01000000", "fatload mmc 0", "fatload usb"], ["saveenv", "store ", "mmc write"]),
    ):
        cesta = boot / meno
        if not cesta.is_file():
            over(False, "", f"{meno} na karte nie je")
            continue
        chyba, text = skript_ubootu(cesta.read_bytes())
        chyba = chyba or next((f"chýba „{m}“" for m in musi if m not in text), None)
        chyba = chyba or next((f"obsahuje zakázané „{n}“" for n in nesmie if n in text), None)
        over(chyba is None, f"{meno}: platný skript U-Boot ({len(text)} znakov)", f"{meno}: {chyba}")
    ext = boot / "u-boot.ext"
    if ext.is_file():
        u = ext.read_bytes()
        over(
            b"SKLENIK x96-max-plus" in u and b"amlogic/meson-sm1-x96-air-gbit.dtb" in u,
            f"u-boot.ext ({len(u)} B): náš U-Boot pre X96, hľadá popis meson-sm1-x96-air-gbit.dtb",
            "u-boot.ext nie je náš U-Boot pre X96",
        )
        over(len(u) < 2 << 20, "u-boot.ext má menej ako 2 MB (nahrá sa na 0x01000000, skripty sú na 0x09000000)", "u-boot.ext je príliš veľký")
        over(b"amlogic/jadro.scr" in u, "u-boot.ext: háčik H262 (amlogic/jadro.scr pred extlinux)", "u-boot.ext nemá háčik H262")
        over(
            b"mmc dev 1 0 ${skl_m}" in u and b"mw.l 0xffe05000 ${skl_c}" in u and b"orchidea-servis.txt" in u,
            "u-boot.ext: karta 5 pokusov od 25 MHz/180° a servisný háčik z USB kľúča (H407)",
            "u-boot.ext nemá opatrné pokusy o kartu H407 (starý u-boot.ext – karta v slote sa nemusí načítať)",
        )
    else:
        over(False, "", "u-boot.ext na karte nie je")

    # H262: jadro po sieti s poistkou – skript oboch zavádzačov Amlogic: číta stav z 2. oddielu, zapisuje len
    # počítadlo jadro/pokus.txt (na miesto, 32 B), pri skúške strážny časovač; nikdy saveenv ani zápis mimo FAT
    cesta = boot / "amlogic" / "jadro.scr"
    if cesta.is_file():
        chyba, text = skript_ubootu(cesta.read_bytes())
        musi = ["jadro/stav.txt", "jadro/pokus.txt 0x20", "env export -t -s 0x20", "wdt start 60000", "wdt stop",
                "booti ${kernel_addr_r}", "sklenik.jadro=", "watchdog.open_timeout="]
        nesmie = ["saveenv", "env save", "store ", "mmc write", "usb write", "fatrm", "rm "]
        chyba = chyba or next((f"chýba „{m}“" for m in musi if m not in text), None)
        chyba = chyba or next((f"obsahuje zakázané „{n}“" for n in nesmie if n in text), None)
        zapisy = [r for r in text.splitlines() if "fatwrite" in r]
        chyba = chyba or next((f"zapisuje inam ako jadro/pokus.txt: {r.strip()}" for r in zapisy if "jadro/pokus.txt" not in r), None)
        over(chyba is None, f"amlogic/jadro.scr: platný skript U-Boot H262 ({len(text)} znakov, zápis len počítadla)",
             f"amlogic/jadro.scr: {chyba}")
    else:
        over(False, "", "amlogic/jadro.scr (H262) na karte nie je")

    if chyby:
        print(f"❌ chýb: {len(chyby)}")
        return 1
    print("✅ karta je pripravená pre Odroid C4 a X96 Max Plus (zavádzače a ovládače dosiek sa overia na skutočných zariadeniach)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
