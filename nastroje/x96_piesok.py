#!/usr/bin/env python3
"""H407 – skúška logiky príkazu štartu X96 Max Plus a servisného merania v simulátore U-Bootu (sandbox).

Použitie: python3 nastroje/x96_piesok.py <adresár zostavy sandbox> <x96-uboot.config> <orchidea-servis.txt>

Simulátor U-Bootu (zostava sandbox_defconfig) beží na počítači CI. Karta je súbor (radič sandbox,mmc ako mmc 1 –
skutočné príkazy mmc dev / fatload mmc 1:1), USB kľúč je súbor pripojený príkazom host bind. Z príkazu štartu sa
mení len to, čo simulátor nemá alebo čo by naozaj štartovalo:
  usb start / usb storage → echo; fatload/fatwrite usb → host; register radiča 0xffe05… → pamäť 0xe05…;
  mmc dev 1 0 <režim> → skutočný mmc dev + zápis hodnoty, ktorú by do registra hodín dal ovládač Amlogic
  (25 MHz fáza 270° = 0x368, 40 MHz = 0x359); sysboot → hlásenie (štart sa „podarí“ pri zvolenej hodnote registra);
  distro_bootcmd a bootflow → hlásenie.
Scenáre: A karta pôjde hneď (25 MHz, 180°), B karta nepôjde nikdy (5 pokusov v poradí, potom distro), C servisné
meranie (súbor s koncami riadkov CRLF, výsledky na USB kľúči), D USB kľúč so systémom má prednosť pred kartou.
Vo všetkých scenároch sa karta nesmie zmeniť (ani bajt). Vlastný kód; mtools, sfdisk a mkfs.vfat len vyrábajú obrazy.
"""
import hashlib
import os
import re
import subprocess
import sys
import tempfile

OK = True


def over(podmienka: bool, dobre: str, zle: str) -> None:
    global OK
    print(("✅ " + dobre) if podmienka else ("❌ " + zle))
    OK = OK and podmienka


def spusti(*prikaz: str, **kw) -> subprocess.CompletedProcess:
    return subprocess.run(list(prikaz), check=True, capture_output=True, text=True, **kw)


def obraz_fat(cesta: str, mib: int, subory: dict) -> None:
    """Obraz s tabuľkou MBR a jedným oddielom FAT32 od 1 MiB (ako karta aj USB kľúč)."""
    with open(cesta, "wb") as f:
        f.truncate(mib << 20)
    spusti("sfdisk", "-q", cesta, input="label: dos\nstart=2048, type=c\n")
    oddiel = f"{cesta}@@1M"
    spusti("mformat", "-i", oddiel, "-F", "-v", "SKUSKA", "::")
    for meno, obsah in subory.items():
        casti = meno.split("/")
        for i in range(1, len(casti)):
            subprocess.run(["mmd", "-i", oddiel, "::" + "/".join(casti[:i])], capture_output=True)
        docasny = cesta + ".subor"
        with open(docasny, "wb") as f:
            f.write(obsah)
        spusti("mcopy", "-i", oddiel, docasny, "::" + meno)
        os.unlink(docasny)


def precitaj_fat(cesta: str, meno: str) -> bytes | None:
    r = subprocess.run(["mtype", "-i", f"{cesta}@@1M", "::" + meno], capture_output=True)
    return r.stdout if r.returncode == 0 else None


def hash_suboru(cesta: str) -> str:
    return hashlib.sha256(open(cesta, "rb").read()).hexdigest()


def uprav(text: str) -> str:
    """Náhrady pre simulátor – všetky ostatné časti príkazu ostávajú doslova."""
    nahrady = [
        ("usb start", "echo T-USB-START"),
        ("usb storage", "echo T-USB-STORAGE"),
        ("sysboot usb ${d}:1 any ${pxefile_addr_r} /extlinux/x96.conf",
         "if fatload host ${d}:1 ${pxefile_addr_r} /extlinux/x96.conf; then echo T-USB-SYSTEM ${d}; poweroff; fi"),
        ("sysboot mmc 1:1 any ${pxefile_addr_r} /extlinux/x96.conf", "run t_sysboot"),
        ("fatload usb ", "fatload host "),
        ("fatwrite usb ", "fatwrite host "),
        ("mmc dev 1 0 ${skl_m}", "run t_mmc_skl"),
        ("mmc dev 1 0 ${dg_m}", "run t_mmc_dg"),
        ("mmc dev 1 0 0", "run t_mmc_0"),
        ("0xffe05", "0xe05"),
        ("run distro_bootcmd", "echo T-DISTRO"),
        ("bootflow scan -lb", "echo T-BOOTFLOW"),
    ]
    for stare, nove in nahrady:
        text = text.replace(stare, nove)
    return text


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    zostava, konfig, servis = (os.path.abspath(a) for a in sys.argv[1:])
    uboot = os.path.join(zostava, "u-boot")
    dtc = os.path.join(zostava, "scripts", "dtc", "dtc")
    mkimage = os.path.join(zostava, "tools", "mkimage")

    m = re.search(r'^CONFIG_BOOTCOMMAND="(.*)"$', open(konfig, encoding="utf-8").read(), re.M)
    if not m:
        over(False, "", f"{konfig}: CONFIG_BOOTCOMMAND chýba")
        return 1
    bootcmd = m.group(1)
    over("\\" not in bootcmd, f"príkaz štartu ({len(bootcmd)} znakov) bez spätných lomiek", "príkaz štartu obsahuje \\")
    for vzor in ("fatwrite", "saveenv", "env save", "mmc write"):
        over(vzor not in bootcmd, f"príkaz štartu nezapisuje ({vzor})", f"príkaz štartu obsahuje {vzor}")

    # servisný súbor smie zapisovať len na USB kľúč, z ktorého sa načítal (fatwrite usb ${skl_usb})
    st = open(servis, encoding="utf-8").read()
    zapisy = re.findall(r"fatwrite \S+ \S+", st)
    over(bool(zapisy) and all(z == "fatwrite usb ${skl_usb}" for z in zapisy),
         f"servisný súbor zapisuje len na svoj USB kľúč ({len(zapisy)}× fatwrite usb ${{skl_usb}})",
         f"servisný súbor zapisuje inam: {zapisy}")
    for vzor in ("saveenv", "env save", "mmc write", "usb write", "fatrm", "erase"):
        over(vzor not in st, f"servisný súbor bez {vzor}", f"servisný súbor obsahuje {vzor}")

    # H407 oprava: skutočný skript jadra A/B (H262) – nastavuje vlastné premenné (skl_pokus …) a nesmie prepísať
    # makrá príkazu štartu (kontrola Fable 24. 12.: náhradný skript chybu zakryl)
    jadro_cmd = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(servis)), "jadro.cmd"))
    skutocny_jadro = "".join(r for r in open(jadro_cmd, encoding="utf-8") if not r.startswith("#"))
    dir_ = tempfile.mkdtemp(prefix="x96-piesok-")
    os.chdir(dir_)

    # popis hardvéru simulátora + karta ako mmc 1 (súbor karta.img); mmc 0 bez súboru (ako Wi-Fi – nepoužíva sa)
    dts = spusti(dtc, "-I", "dtb", "-O", "dts", os.path.join(zostava, "u-boot.dtb")).stdout
    dts += ('\n/ {\n\taliases { mmc0 = "/sklenik-mmc0"; mmc1 = "/sklenik-mmc1"; };\n'
            '\tsklenik-mmc0 { compatible = "sandbox,mmc"; };\n'
            '\tsklenik-mmc1 { compatible = "sandbox,mmc"; filename = "karta.img"; };\n};\n')
    open("piesok.dts", "w").write(dts)
    spusti(dtc, "-I", "dts", "-O", "dtb", "-o", "piesok.dtb", "piesok.dts")

    # skript jadra A/B (H262) – v skúške len ohlási, odkiaľ ho príkaz štartu spustil
    open("jadro.txt", "w").write("echo T-JADRO ${skl_if} ${skl_cis}\n" + skutocny_jadro)
    spusti(mkimage, "-C", "none", "-A", "arm64", "-T", "script", "-n", "skuska", "-d", "jadro.txt", "jadro.scr")
    jadro_scr = open("jadro.scr", "rb").read()
    image = bytes((i * 7 + 3) & 0xFF for i in range(1 << 20))  # „jadro“ 1 MiB
    x96conf = b"LABEL skuska\n  LINUX /amlogic/Image\n"
    # servisný súbor s tými istými náhradami a s koncami riadkov Windows (CRLF) – env import -r ich musí zvládnuť
    servis_text = open(servis, encoding="utf-8").read().replace("\r\n", "\n")
    servis_crlf = uprav(servis_text).replace("\n", "\r\n").encode()

    premenne = {
        "scriptaddr": "0x100000", "pxefile_addr_r": "0x200000", "kernel_addr_r": "0x1000000",
        # simulovaný ovládač: po spustení karty dá do registra hodín svoje nastavenie (fáza 270°)
        "t_mmc_skl": "mmc dev 1 0 ${skl_m} && if itest ${skl_m} -eq 0; then mw.l 0xe05000 368; else mw.l 0xe05000 359; fi",
        "t_mmc_dg": "mmc dev 1 0 ${dg_m} && if itest ${dg_m} -eq 0; then mw.l 0xe05000 368; else mw.l 0xe05000 359; fi",
        "t_mmc_0": "mmc dev 1 0 0 && mw.l 0xe05000 368",
        "t_sysboot": "setexpr.l t_r *0xe05000; echo T-SYSBOOT ${skl_m} ${t_r}; "
                     "if test \"${t_r}\" = \"${t_ok}\"; then echo T-KARTA-SYSTEM; poweroff; fi",
        "t_boot": uprav(bootcmd),
    }

    def scenar(nazov: str, kluc: dict, t_ok: str) -> tuple[str, str]:
        obraz_fat("karta.img", 64, {"extlinux/x96.conf": x96conf, "amlogic/Image": image, "amlogic/jadro.scr": jadro_scr})
        obraz_fat("kluc.img", 40, kluc)
        pred = hash_suboru("karta.img")
        env = dict(premenne, t_ok=t_ok)
        with open("env.txt", "w") as f:
            for k, v in env.items():
                f.write(f"{k}={v}\n")
        velkost = os.path.getsize("env.txt")
        prikaz = (f"host bind 0 kluc.img; mw.l 0xe05004 a1b2c3; mw.l 0xe05008 0; mw.l 0xe0500c 5; "
                  f"load hostfs - 0x3000000 env.txt; env import -t 0x3000000 {velkost:#x}; run t_boot")
        r = subprocess.run([uboot, "-d", "piesok.dtb", "-c", prikaz], capture_output=True, text=True, timeout=300)
        vystup = r.stdout + r.stderr
        open(f"vystup-{nazov}.txt", "w").write(vystup)
        over(hash_suboru("karta.img") == pred, f"{nazov}: karta nezmenená", f"{nazov}: KARTA SA ZMENILA")
        vysledok = precitaj_fat("kluc.img", "orchidea-vysledok.txt")
        return vystup, (vysledok or b"").decode(errors="replace")

    def poradie(vystup: str) -> list[str]:
        return re.findall(r"T-SYSBOOT (\S+) (\S+)", vystup)

    # A: karta ide pri prvom, najopatrnejšom nastavení (25 MHz, fáza 180° = 0x268)
    v, _ = scenar("A", {}, "268")
    over(poradie(v) == [("0", "268")] and "T-KARTA-SYSTEM" in v and "T-JADRO mmc 1" in v,
         "A: karta štartuje pri prvom pokuse – režim 0, register 0x268 (25 MHz, 180°), háčik jadro.scr z mmc 1",
         f"A: poradie {poradie(v)}")
    over(v.find("T-USB-START") < v.find("karta - rezim 0 takt 268"), "A: USB kľúč sa hľadá pred kartou", "A: karta pred USB")

    # B: karta nejde nikdy – päť pokusov v poradí od najopatrnejšieho, potom distro_bootcmd a bootflow
    v, _ = scenar("B", {}, "nikdy")
    ocak = [("0", "268"), ("0", "202"), ("0", "368"), ("2", "259"), ("2", "359")]
    over(poradie(v) == ocak, "B: 5 pokusov 25 MHz/180° → 12 MHz/180° → 25 MHz/270° → 40 MHz/180° → 40 MHz/270°",
         f"B: poradie {poradie(v)}")
    over(v.count("T-JADRO mmc 1") == 5, "B: háčik jadro.scr pri každom pokuse", f"B: jadro.scr {v.count('T-JADRO mmc 1')}×")
    i = [v.find(t) for t in ("T-DISTRO", "T-BOOTFLOW", "system sa nenasiel")]
    over(min(i) > v.rfind("T-SYSBOOT") and i == sorted(i), "B: potom distro_bootcmd, bootflow a nápis",
         f"B: koniec príkazu {i}")

    # C: servisné meranie – súbor s CRLF na USB kľúči, výsledky na ten istý kľúč
    v, vys = scenar("C", {"orchidea-servis.txt": servis_crlf}, "nikdy")
    print("orchidea-vysledok.txt:\n" + vys)
    d = dict(r.split("=", 1) for r in vys.splitlines() if "=" in r)
    over(d.get("dg_ver") == "3-H407", "C: servis prebehol (dg_ver 3-H407)", f"C: dg_ver {d.get('dg_ver')}")
    over(d.get("dg_maly", "").startswith("ok-"), f"C: malý súbor {d.get('dg_maly')}", f"C: malý súbor {d.get('dg_maly')}")
    ocak_t = {"dg_t1": "25MHz-faza180:ok-ok-reg-268", "dg_t2": "12MHz-faza180:ok-ok-reg-202",
              "dg_t3": "16MHz-faza180:ok-ok-reg-27f", "dg_t4": "25MHz-faza270:ok-ok-reg-368",
              "dg_t5": "12MHz-faza270:ok-ok-reg-302", "dg_t6": "40MHz-faza180:ok-ok-reg-259",
              "dg_t7": "40MHz-faza270:ok-ok-reg-359"}
    over(all(d.get(k) == h for k, h in ocak_t.items()), "C: 7 nastavení, každé 2× prečítané, register správne",
         f"C: {[(k, d.get(k)) for k in ocak_t]}")
    over(d.get("dg_r1") == "a1b2c3" and d.get("dg_r3") == "5", "C: registre radiča zapísané (r1 a1b2c3, r3 5)",
         f"C: registre {d.get('dg_r1')} {d.get('dg_r3')}")
    over(d.get("dg_pokusy") == "-_0-268_0-202_0-_2-259_2-_koniec-" and d.get("dg_krok") == "start-z-karty",
         "C: každý pokus o štart z karty zaznamenaný, nakoniec „koniec“", f"C: pokusy {d.get('dg_pokusy')} {d.get('dg_krok')}")
    over(poradie(v) == ocak, "C: po servise štart z karty ako bez servisu", f"C: poradie {poradie(v)}")

    # D: USB kľúč so systémom má prednosť – karta sa vôbec neskúša
    v, _ = scenar("D", {"extlinux/x96.conf": x96conf}, "268")
    over("T-USB-SYSTEM 0" in v and "karta - rezim" not in v, "D: systém z USB kľúča, karta sa neskúša",
         "D: USB kľúč nemá prednosť")

    if not OK:
        for n in "ABCD":
            p = f"vystup-{n}.txt"
            if os.path.exists(p):
                print(f"--- výstup simulátora {n} ---\n" + open(p).read()[-4000:])
    return 0 if OK else 1


if __name__ == "__main__":
    sys.exit(main())
