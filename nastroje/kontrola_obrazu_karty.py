#!/usr/bin/env python3
"""A19: kontrola obrazu karty ORCHIDEA OS (orchidea-obraz.img, do 25. 12. 2026 sklenik-rpi.img) po zostavení a skrátení v CI.

Prvý oddiel nových kariet má od 4. 12. 2026 1 GiB, od 14. 12. 2026 (H263) 4 GiB (staršie karty sa nemenia). Obraz končí za posledným
použitým klastrom – voľné klastre netreba nosiť v obraze ani zapisovať na kartu (ich obsah súborový systém FAT
nečíta). Kontrola len čítaním overí:
  - tabuľku oddielov MBR: podpis, prvý oddiel FAT32 (typ 0x0C, zavádzací) od sektora 8192 (4 MiB) s očakávanou
    dĺžkou, ostatné záznamy prázdne,
  - dĺžku obrazu: zarovnaná na 4 MiB, nie za koncom oddielu,
  - hlavičku FAT32 (BPB podľa Microsoft fatgen103): sektor 512 B, klaster, 32 vyhradených sektorov, 2 kópie FAT,
    BPB_TotSec32 = dĺžka oddielu, tabuľka FAT pokryje všetky klastre, aspoň 65 525 klastrov (inak nie je FAT32),
    koreň v klastri 2, FSInfo v sektore 1, záloha zavádzacieho sektora v sektore 6, menovka a podpisy,
  - záložný zavádzací sektor je zhodný s prvým, podpisy FSInfo,
  - obe kópie FAT sú v obraze celé a rovnaké, záznamy 0 a 1,
  - každý použitý klaster je v obraze (za koncom obrazu sú len voľné klastre) a počet voľných klastrov vo FSInfo
    (ak je známy) sedí s tabuľkou FAT.
fsck.fat (nezávislý rozhodca) sa v CI spúšťa zvlášť na celom oddiele.

Použitie: python3 nastroje/kontrola_obrazu_karty.py <obraz karty> <sektorov prvého oddielu> [sektorov na klaster]
Len štandardná knižnica Pythonu.
"""

import os
import struct
import sys

SEKTOR = 512
ODDIEL_OD = 8192  # 4 MiB
ZAROVNANIE = 4 << 20


def main() -> int:
    cesta = sys.argv[1]
    ocakavana_dlzka = int(sys.argv[2])
    ocakavany_klaster = int(sys.argv[3]) if len(sys.argv) > 3 else 8
    dlzka = os.path.getsize(cesta)
    chyby = []

    def over(podmienka: bool, dobre: str, zle: str) -> bool:
        print(f"- ✅ {dobre}" if podmienka else f"- ❌ {zle}")
        if not podmienka:
            chyby.append(zle)
        return podmienka

    with open(cesta, "rb") as f:

        def citaj(posun: int, n: int) -> bytes:
            f.seek(posun)
            return f.read(n)

        mbr = citaj(0, SEKTOR)
        over(mbr[510:512] == b"\x55\xaa", "tabuľka oddielov MBR má podpis", "chýba podpis tabuľky oddielov")
        priznak, typ = mbr[446], mbr[450]
        zaciatok, sektorov = struct.unpack_from("<II", mbr, 454)
        over(
            priznak == 0x80 and typ == 0x0C and zaciatok == ODDIEL_OD,
            "prvý oddiel FAT32 (0x0C) od 4 MiB, zavádzací",
            f"prvý oddiel: príznak {priznak:#x}, typ {typ:#x}, začiatok {zaciatok}",
        )
        over(
            sektorov == ocakavana_dlzka,
            f"prvý oddiel má {sektorov} sektorov ({sektorov * SEKTOR >> 20} MiB)",
            f"prvý oddiel má {sektorov} sektorov, čaká sa {ocakavana_dlzka}",
        )
        over(all(b == 0 for b in mbr[462:510]), "ostatné záznamy tabuľky sú prázdne", "tabuľka má ďalšie záznamy")
        koniec_oddielu = (zaciatok + sektorov) * SEKTOR
        over(
            dlzka % ZAROVNANIE == 0 and ZAROVNANIE < dlzka <= koniec_oddielu,
            f"obraz má {dlzka >> 20} MiB (zarovnané na 4 MiB), oddiel siaha po {koniec_oddielu >> 20} MiB",
            f"dĺžka obrazu {dlzka} B nie je zarovnaná na 4 MiB alebo je mimo oddielu (koniec {koniec_oddielu} B)",
        )

        z = zaciatok * SEKTOR
        bpb = citaj(z, SEKTOR)
        bps, spc, rez, nf, korenovych, tot16, media, fat16 = struct.unpack_from("<HBHBHHBH", bpb, 11)
        tot32, fat32 = struct.unpack_from("<II", bpb, 32)
        ext, verzia, koren, fsinfo, zaloha = struct.unpack_from("<HHIHH", bpb, 40)
        over(
            bps == SEKTOR and spc == ocakavany_klaster and rez == 32 and nf == 2,
            f"BPB: sektor {bps} B, klaster {spc * bps // 1024} KiB, 32 vyhradených sektorov, 2 kópie FAT",
            f"BPB: sektor {bps}, klaster {spc} sektorov, vyhradené {rez}, kópií FAT {nf}",
        )
        over(
            korenovych == 0 and tot16 == 0 and fat16 == 0 and media == 0xF8 and verzia == 0,
            "BPB: polia FAT12/16 nulové, médium 0xF8, verzia 0.0",
            f"BPB: koreňových {korenovych}, TotSec16 {tot16}, FATSz16 {fat16}, médium {media:#x}, verzia {verzia}",
        )
        over(
            tot32 == sektorov,
            f"súborový systém pokrýva celý oddiel ({tot32} sektorov)",
            f"BPB_TotSec32 {tot32} ≠ dĺžka oddielu {sektorov}",
        )
        data = rez + nf * fat32
        klastrov = (tot32 - data) // spc if spc else 0
        over(
            klastrov >= 65525 and (klastrov + 2) * 4 <= fat32 * SEKTOR,
            f"{klastrov} klastrov (FAT32), tabuľka FAT {fat32} sektorov ich pokryje",
            f"{klastrov} klastrov, tabuľka FAT {fat32} sektorov",
        )
        over(
            koren == 2 and fsinfo == 1 and zaloha == 6 and ext & 0x80 == 0,
            "koreň v klastri 2, FSInfo v sektore 1, záloha zavádzacieho sektora v sektore 6, zrkadlené FAT",
            f"koreň {koren}, FSInfo {fsinfo}, záloha {zaloha}, ExtFlags {ext:#x}",
        )
        over(
            bpb[66] == 0x29 and bpb[71:82] == b"SKLENIK    " and bpb[82:90] == b"FAT32   " and bpb[510:512] == b"\x55\xaa",
            "menovka SKLENIK, FAT32, podpisy zavádzacieho sektora",
            f"menovka {bpb[71:82]!r}, typ {bpb[82:90]!r}, podpis {bpb[510:512].hex()}",
        )
        over(citaj(z + zaloha * SEKTOR, SEKTOR) == bpb, "záložný zavádzací sektor je zhodný", "záloha zavádzacieho sektora sa líši")
        fi = citaj(z + fsinfo * SEKTOR, SEKTOR)
        over(
            fi[0:4] == b"RRaA" and fi[484:488] == b"rrAa" and fi[508:512] == b"\x00\x00\x55\xaa",
            "FSInfo má podpisy",
            "FSInfo nemá podpisy",
        )

        tabulky = [citaj(z + (rez + k * fat32) * SEKTOR, fat32 * SEKTOR) for k in range(nf)]
        if not over(
            all(len(t) == fat32 * SEKTOR for t in tabulky) and len(set(tabulky)) == 1,
            "obe kópie FAT sú v obraze celé a rovnaké",
            "tabuľka FAT nie je v obraze celá alebo sa kópie líšia",
        ):
            print(f"❌ chýb: {len(chyby)}")
            return 1
        fat = tabulky[0]
        zaznam = lambda c: struct.unpack_from("<I", fat, 4 * c)[0] & 0x0FFFFFFF  # noqa: E731
        over(
            zaznam(0) == 0x0FFFFFF8 and zaznam(1) >= 0x0FFFFFF8,
            "FAT: záznam 0 = médium, 1 = koniec reťaze",
            f"FAT: záznam 0 {zaznam(0):#x}, 1 {zaznam(1):#x}",
        )
        pouzite = [c for c in range(2, klastrov + 2) if zaznam(c) != 0]
        posledny = max(pouzite) if pouzite else 2
        koniec_udajov = z + (data + (posledny - 1) * spc) * SEKTOR
        over(
            koniec_udajov <= dlzka,
            f"všetky použité klastre ({len(pouzite)}, posledný {posledny}) sú v obraze – údaje po "
            f"{koniec_udajov / (1 << 20):.1f} MiB, ďalej len voľné klastre",
            f"použitý klaster {posledny} končí na {koniec_udajov} B – za koncom obrazu ({dlzka} B)",
        )
        over(
            dlzka - koniec_udajov < ZAROVNANIE,
            f"obraz je skrátený (za údajmi {(dlzka - koniec_udajov) / (1 << 20):.1f} MiB)",
            f"obraz nie je skrátený – za údajmi je {(dlzka - koniec_udajov) >> 20} MiB",
        )
        volne_fsinfo = struct.unpack_from("<I", fi, 488)[0]
        volne = klastrov - len(pouzite)
        over(
            volne_fsinfo in (0xFFFFFFFF, volne),
            f"voľných klastrov {volne} ({volne * spc * SEKTOR >> 20} MiB), FSInfo sedí",
            f"FSInfo udáva {volne_fsinfo} voľných klastrov, tabuľka FAT {volne}",
        )

    if chyby:
        print(f"❌ chýb: {len(chyby)}")
        return 1
    print(f"✅ obraz karty: prvý oddiel {sektorov * SEKTOR >> 20} MiB, v obraze {dlzka >> 20} MiB (A19)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
