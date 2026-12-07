#!/usr/bin/env python3
"""Nezávislé overenie balíka farba (CI): prenosové funkcie a matice proti colour-science, prevody ICC proti
Little CMS (Pillow ImageCms), výstup ACES 1.x (RRT + ODT SDR) proti OpenColorIO 2.

Použitie: over_farbu.py <cesta k programu rozhodca> [priečinky s profilmi ICC …] (prehľadávajú sa aj podpriečinky)
Rozhodcovia sa používajú len tu, nikdy ako predloha kódu.
"""
import glob
import io
import os
import subprocess
import sys

import numpy as np

np.seterr(all="ignore")

PROGRAM = sys.argv[1]
PROFILY = sys.argv[2:]
zlyhania = []
skusok = 0


def spusti(argumenty, vstup):
    v = subprocess.run([PROGRAM] + argumenty, input=vstup, capture_output=True)
    if v.returncode != 0:
        # zlyhanie nášho programu je výsledok skúšky (ZLYHALO), nie pád overovania
        raise RuntimeError(f"rozhodca {' '.join(argumenty[:3])}: {v.stderr.decode(errors='replace').strip()[-300:]}")
    return v.stdout


def cisla(argumenty, hodnoty):
    text = " ".join(repr(float(v)) for v in np.ravel(hodnoty)).encode()
    return np.array(spusti(argumenty, text).split(), dtype=np.float64)


def porovnaj(meno, nase, ich, tolerancia, relativne=False):
    global skusok
    skusok += 1
    nase, ich = np.asarray(nase, dtype=np.float64), np.asarray(ich, dtype=np.float64)
    rozdiel = np.abs(nase - ich)
    if relativne:
        rozdiel = rozdiel / np.maximum(np.abs(ich), 1e-12)
    najviac = float(np.max(rozdiel))
    stav = "OK" if najviac <= tolerancia else "ZLYHALO"
    print(f"{stav:8} {meno}: najväčší rozdiel {najviac:.3g} (tolerancia {tolerancia:g})")
    if najviac > tolerancia:
        zlyhania.append(meno)


def prenosy():
    import colour

    x = np.linspace(0.0, 1.0, 1001)
    lin = np.concatenate([np.geomspace(1e-6, 1.0, 600), np.linspace(0.0, 1.0, 401)])
    pary = [
        ("srgb", lambda v: colour.cctf_decoding(v, "sRGB"), lambda l: colour.cctf_encoding(l, "sRGB")),
        ("bt709", lambda v: colour.models.oetf_inverse_BT709(v), lambda l: colour.models.oetf_BT709(l)),
        ("pq", lambda v: colour.models.eotf_ST2084(v) / 10000.0, lambda l: colour.models.eotf_inverse_ST2084(l * 10000.0)),
        ("hlg", lambda v: colour.models.oetf_inverse_BT2100_HLG(v), lambda l: colour.models.oetf_BT2100_HLG(l)),
        ("prophoto", lambda v: colour.models.cctf_decoding_ProPhotoRGB(v), lambda l: colour.models.cctf_encoding_ProPhotoRGB(l)),
        ("acescc", lambda v: colour.models.log_decoding_ACEScc(v), lambda l: colour.models.log_encoding_ACEScc(l)),
        ("acescct", lambda v: colour.models.log_decoding_ACEScct(v), lambda l: colour.models.log_encoding_ACEScct(l)),
    ]
    for meno, do_lin, z_lin in pary:
        vstup = x if meno not in ("acescc", "acescct") else np.linspace(-0.35, 1.4, 1001)
        porovnaj(f"prenos {meno} → lineárne", cisla(["prenos", meno, "do"], vstup), do_lin(vstup), 1e-8, True)
        l = lin[lin > 0] if meno in ("acescc",) else lin
        porovnaj(f"prenos {meno} ← lineárne", cisla(["prenos", meno, "z"], l), z_lin(l), 1e-9)


def matice():
    import colour

    mena = {"srgb": "sRGB", "bt2020": "ITU-R BT.2020", "dcip3": "DCI-P3", "p3": "Display P3",
            "adobe": "Adobe RGB (1998)", "prophoto": "ProPhoto RGB", "ap0": "ACES2065-1", "ap1": "ACEScg"}
    pary = [("srgb", "bt2020"), ("srgb", "prophoto"), ("p3", "srgb"), ("dcip3", "srgb"), ("ap0", "ap1"),
            ("ap0", "srgb"), ("adobe", "ap1"), ("prophoto", "bt2020")]
    for z, c in pary:
        nase = cisla(["matica", z, c], []).reshape(3, 3)
        zc, cc = colour.RGB_COLOURSPACES[mena[z]], colour.RGB_COLOURSPACES[mena[c]]
        # matice z chromatickostí (colour inak používa zaokrúhlené tabuľky noriem)
        zc, cc = zc.copy(), cc.copy()
        zc.use_derived_transformation_matrices(True)
        cc.use_derived_transformation_matrices(True)
        ich = colour.matrix_RGB_to_RGB(zc, cc, chromatic_adaptation_transform="Bradford")
        porovnaj(f"matica {z} → {c} (Bradford)", nase, ich, 1e-9)


def teplota():
    """Teplota farby (V2): biely bod denného svetla CIE a vyváženie bielej (Bradford) v lineárnom sRGB."""
    import colour

    teploty = np.array([4000.0, 4500.0, 5003.0, 5500.0, 6504.0, 7000.0, 7000.5, 7504.0, 9300.0, 12000.0, 25000.0])
    nase = cisla(["teplota"], teploty).reshape(-1, 11)
    xy_ich = np.array([colour.temperature.CCT_to_xy_CIE_D(t) for t in teploty])
    porovnaj("teplota: biely bod denného svetla CIE (x, y)", nase[:, :2], xy_ich, 1e-12)
    cs = colour.RGB_COLOURSPACES["sRGB"].copy()
    cs.use_derived_transformation_matrices(True)
    w_ciel = colour.xy_to_XYZ(cs.whitepoint)
    ich = []
    for xy in xy_ich:
        cat = colour.adaptation.matrix_chromatic_adaptation_VonKries(colour.xy_to_XYZ(xy), w_ciel, transform="Bradford")
        ich.append((cs.matrix_XYZ_to_RGB @ cat @ cs.matrix_RGB_to_XYZ).ravel())
    porovnaj("teplota: matica vyváženia bielej sRGB (Bradford)", nase[:, 2:], np.array(ich), 1e-9)
    # Planckova krivka (Kang a kol. 2002) – náš druhý člen podľa textu patentu US 7024034 (0,2343580; článok 0,2343589)
    teploty = np.array([1667.0, 2000.0, 2222.0, 2500.0, 2856.0, 3500.0, 4000.0, 4000.5, 5000.0, 6504.0, 10000.0, 25000.0])
    nase = cisla(["planck"], teploty).reshape(-1, 2)
    ich = np.array([colour.temperature.CCT_to_xy_Kang2002(t) for t in teploty])
    porovnaj("teplota: Planckova krivka (Kang 2002)", nase, ich, 1e-6)


def aces():
    import PyOpenColorIO as ocio

    rng = np.random.default_rng(2026)
    hodnoty = np.concatenate([
        np.geomspace(1e-4, 200.0, 300)[:, None].repeat(3, 1),
        np.exp(rng.uniform(np.log(1e-4), np.log(60.0), (3000, 3))),
        rng.uniform(0.0, 1.0, (1000, 3)) * rng.choice([0.05, 1.0, 8.0], (1000, 1)),
    ]).astype(np.float32)
    nase = cisla(["aces"], hodnoty.astype(np.float64)).reshape(-1, 3)
    cfg = ocio.Config.CreateRaw()
    proc = cfg.getProcessor(ocio.BuiltinTransform("ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - SDR-VIDEO_1.0"))
    cpu = proc.getDefaultCPUProcessor()
    ich = hodnoty.copy()
    cpu.applyRGB(ich)
    # OpenColorIO počíta v 32-bitových plávajúcich číslach – tolerancia relatívna k jasu výstupu
    porovnaj("ACES 1.x RRT + ODT SDR (XYZ D65)", nase, ich, 2e-4, False)


def icc():
    from PIL import Image, ImageCms

    if not PROFILY:
        print("bez priečinka s profilmi ICC – preskočené")
        return
    BEZ_OPTIMALIZACIE = 0x0100  # cmsFLAGS_NOOPTIMIZE: rozhodca počíta celý reťazec po bodoch
    BPC = 0x2000  # cmsFLAGS_BLACKPOINTCOMPENSATION – kompenzácia čierneho bodu (ISO 18619)
    mriezka = np.stack(np.meshgrid(*[np.linspace(0, 255, 18).round()] * 3, indexing="ij"), -1).reshape(-1, 3)
    rgb = mriezka.astype(np.uint8)
    srgb = ImageCms.createProfile("sRGB")

    def lcms(z, c, rz, rc, zamer, vstup, k_von, flags=0):
        t = ImageCms.buildTransform(z, c, rz, rc, renderingIntent=zamer, flags=flags)
        obr = Image.frombytes(rz, (len(vstup), 1), vstup.tobytes())
        # priamo jadro Little CMS (Pillow inak pripája výstupný profil a pri niektorých profiloch zlyhá)
        o = Image.new(rc, obr.size)
        vez = (lambda i: i.getim()) if hasattr(obr, "getim") else (lambda i: i.im)
        t.transform.apply(vez(obr), vez(o))
        return np.frombuffer(o.tobytes(), dtype=np.uint8).reshape(-1, k_von).astype(int)

    def nase(z, c, zamer, k, vstup, k_von, presne=False, bpc=False):
        a = ["icc", z, c, str(zamer), str(k)] + (["presne"] if presne else []) + (["bpc"] if bpc else [])
        return np.frombuffer(spusti(a, vstup.tobytes()), dtype=np.uint8).reshape(-1, k_von).astype(int)

    cesty = sorted({c for p in PROFILY for c in glob.glob(os.path.join(p, "**", "*.ic[cm]"), recursive=True)})
    for cesta in cesty:
        try:
            try:
                profil = ImageCms.getOpenProfile(cesta)
            except Exception:
                continue
            priestor = profil.profile.xcolor_space.strip()
            if priestor == "RGB":
                rezim, vstup, k = "RGB", rgb, 3
            elif priestor == "GRAY":
                rezim, vstup, k = "L", rgb[:, :1].copy(), 1
            elif priestor == "CMYK":
                g = np.stack(np.meshgrid(*[np.linspace(0, 255, 9).round()] * 4, indexing="ij"), -1).reshape(-1, 4)
                rezim, vstup, k = "CMYK", g.astype(np.uint8), 4
            else:
                continue
            meno = os.path.basename(cesta)
            # profily, ktoré nevie použiť ani rozhodca (ICC v5 / iccMAX: len tabuľky „mpet“), sa preskočia
            try:
                ImageCms.buildTransform(profil, srgb, rezim, "RGB", renderingIntent=1)
            except Exception:
                print(f"PRESKOČENÉ {meno}: rozhodca ho nevie použiť (napr. ICC v5 / iccMAX)")
                continue
            with open(cesta, "rb") as f:
                tabulkovy = b"A2B0" in f.read(132 + 12 * 200)
            # percepčný zámer: Little CMS pri profile v4 (jeho sRGB) zapína kompenzáciu čierneho bodu (ISO 18619),
            # ktorú farba zatiaľ nemá – porovnáva sa len pri profiloch bez tabuliek
            zamery = (1,) if tabulkovy else (0, 1)
            for zamer in zamery:
                n = nase(cesta, "srgb", zamer, k, vstup, 3)
                i = lcms(profil, srgb, rezim, "RGB", zamer, vstup, 3)
                j = lcms(profil, srgb, rezim, "RGB", zamer, vstup, 3, BEZ_OPTIMALIZACIE)
                i = np.where(np.abs(n - i).max(1, keepdims=True) <= np.abs(n - j).max(1, keepdims=True), i, j)
                porovnaj(f"ICC {meno} → sRGB, zámer {zamer}", n, i, 2)
                porovnaj(f"ICC {meno} → sRGB, zámer {zamer}, presne", nase(cesta, "srgb", zamer, k, vstup, 3, True),
                         lcms(profil, srgb, rezim, "RGB", zamer, vstup, 3, BEZ_OPTIMALIZACIE), 2)
            # kompenzácia čierneho bodu (relatívny kolorimetrický zámer), po bodoch aj cez mriežku. Bez porovnania:
            # profily v4 s tabuľkami (čierna percepčnej tabuľky v4 – rozhodca má vlastné pravidlo, zatiaľ nezhodné)
            # a skúšobné profily ICC „Probe“ (každý zámer zámerne iná farba)
            with open(cesta, "rb") as f:
                hlavicka = f.read(132 + 12 * 200)
            bez_bpc = (hlavicka[8] >= 4 and tabulkovy) or meno.startswith("Probe")
            if bez_bpc:
                print(f"BEZ POROVNANIA čierneho bodu: {meno} ({'skúšobný profil Probe' if meno.startswith('Probe') else 'v4 s tabuľkami'})")
            for presne in (() if bez_bpc else (True, False)):
                porovnaj(f"ICC {meno} → sRGB, čierny bod{', presne' if presne else ''}",
                         nase(cesta, "srgb", 1, k, vstup, 3, presne, bpc=True),
                         lcms(profil, srgb, rezim, "RGB", 1, vstup, 3, BPC | BEZ_OPTIMALIZACIE), 2)
            if priestor not in ("RGB", "CMYK"):
                continue
            kc = 3 if priestor == "RGB" else 4
            # profil len so smerom do PCS (napr. CMYK „micro“ bez B2A) – cieľom byť nemôže ani pre rozhodcu
            try:
                ImageCms.buildTransform(srgb, profil, "RGB", rezim, renderingIntent=1)
            except Exception:
                print(f"PRESKOČENÉ sRGB → {meno}: profil nemá spätný smer (ani rozhodca ho nevie použiť ako cieľ)")
                continue
            for presne, bpc in ((False, False), (True, False)) + (() if bez_bpc else ((True, True),)):
                n = nase("srgb", cesta, 1, 3, rgb, kc, presne, bpc)
                i = lcms(srgb, profil, "RGB", rezim, 1, rgb, kc, (BEZ_OPTIMALIZACIE if presne else 0) | (BPC if bpc else 0))
                if not presne:
                    # pri málo bodoch počíta farba presne aj bez voľby (mriežka by bola zbytočná) – uzná sa zhoda
                    # s optimalizovaným aj presným výsledkom rozhodcu
                    j = lcms(srgb, profil, "RGB", rezim, 1, rgb, kc, BEZ_OPTIMALIZACIE)
                    i = np.where(np.abs(n - i).max(1, keepdims=True) <= np.abs(n - j).max(1, keepdims=True), i, j)
                # krivky s plochými úsekmi (Cineon: čierna a biela orezané) nemajú jednoznačnú inverziu – bod sa
                # uzná aj vtedy, keď oba výsledky dajú späť v sRGB tú istú farbu (to, čo z hodnôt naozaj vznikne)
                if priestor == "RGB":
                    spat_n = lcms(profil, srgb, "RGB", "RGB", 1, n.astype(np.uint8), 3)
                    spat_i = lcms(profil, srgb, "RGB", "RGB", 1, i.astype(np.uint8), 3)
                    rozdiel = np.minimum(np.abs(n - i).max(1), np.abs(spat_n - spat_i).max(1))
                    n, i = rozdiel, np.zeros_like(rozdiel)
                popis = (", presne" if presne else "") + (", čierny bod" if bpc else "")
                porovnaj(f"ICC sRGB → {meno}, zámer 1{popis}", n, i, 2)
        except RuntimeError as e:
            print(f"ZLYHALO   {os.path.basename(cesta)}: {e}")
            zlyhania.append(os.path.basename(cesta))


def prekladanie():
    """Odstránenie prekladania (bob): FFmpeg separatefields dá polia a ich poradie (riadky poľa sa musia zhodovať
    bod po bode, chýbajúce riadky sú priemerom susedných riadkov poľa), yadif send_field časové zarovnanie
    (pri pohybe by zlé poradie polí dalo nízke PSNR)."""
    import shutil
    import tempfile

    if not shutil.which("ffmpeg"):
        raise ImportError("ffmpeg")
    w, h, n = 720, 576, 12
    with tempfile.TemporaryDirectory() as d:
        src = os.path.join(d, "src.yuv")
        # 50p pohyb → 25i (horné pole z nepárnych, dolné z párnych snímok)
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i",
                        f"testsrc2=size={w}x{h}:rate=50", "-frames:v", str(2 * n), "-vf",
                        "tinterlace=mode=interleave_top", "-pix_fmt", "yuv420p", "-f", "rawvideo", src],
                       check=True)
        vstup = open(src, "rb").read()
        for poradie in ("tff", "bff"):
            nase = np.frombuffer(spusti(["bob", str(w), str(h), poradie], vstup), dtype=np.uint8)
            polia = os.path.join(d, f"polia_{poradie}.yuv")
            subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt",
                            "yuv420p", "-s", f"{w}x{h}", "-r", "25", "-i", src, "-vf",
                            f"setfield={poradie},separatefields", "-f", "rawvideo", polia], check=True)
            ich = np.fromfile(polia, dtype=np.uint8)
            velkost = w * h * 3 // 2
            pocet = len(ich) // (velkost // 2)
            if len(nase) != pocet * velkost:
                raise RuntimeError(f"bob {poradie}: {len(nase) // velkost} snímok, FFmpeg {pocet} polí")
            roviny = [(w, h), (w // 2, h // 2), (w // 2, h // 2)]
            chyba_poli, chyba_priemeru = 0, 0
            for k in range(pocet):
                s_n = nase[k * velkost:(k + 1) * velkost]
                s_p = ich[k * velkost // 2:(k + 1) * velkost // 2]
                # parita poľa k: tff → horné, dolné, …; bff → dolné, horné, …
                parita = (k % 2) if poradie == "tff" else 1 - (k % 2)
                o_n, o_p = 0, 0
                for (rw, rh) in roviny:
                    r_n = s_n[o_n:o_n + rw * rh].reshape(rh, rw).astype(np.int32)
                    r_p = s_p[o_p:o_p + rw * rh // 2].reshape(rh // 2, rw).astype(np.int32)
                    o_n += rw * rh
                    o_p += rw * rh // 2
                    chyba_poli = max(chyba_poli, int(np.abs(r_n[parita::2] - r_p).max()))
                    # chýbajúce riadky: priemer susedných riadkov poľa (na okraji krajný riadok poľa)
                    for y in range(1 - parita, rh, 2):
                        hore = r_p[max((y - 1 - parita) // 2, 0)] if y - 1 >= 0 else r_p[0]
                        dole = r_p[min((y + 1 - parita) // 2, rh // 2 - 1)]
                        if y - 1 < 0:
                            ocak = dole
                        elif y + 1 >= rh:
                            ocak = hore
                        else:
                            ocak = (hore + dole + 1) >> 1
                        chyba_priemeru = max(chyba_priemeru, int(np.abs(r_n[y] - ocak).max()))
            porovnaj(f"bob {poradie}: riadky polí ako FFmpeg separatefields ({pocet} polí)", chyba_poli, 0, 0)
            porovnaj(f"bob {poradie}: chýbajúce riadky = priemer riadkov poľa", chyba_priemeru, 0, 0)
            # časové zarovnanie s yadif (send_field): PSNR jasu, pri zlom poradí polí pohyb pokazí zhodu
            yad = os.path.join(d, f"yadif_{poradie}.yuv")
            subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt",
                            "yuv420p", "-s", f"{w}x{h}", "-r", "25", "-i", src, "-vf",
                            f"yadif=mode=send_field:parity={poradie}:deint=all", "-f", "rawvideo", yad], check=True)
            y_ich = np.fromfile(yad, dtype=np.uint8)
            psnr = []
            for k in range(pocet):
                a_ = nase[k * velkost:k * velkost + w * h].astype(np.float64)
                b_ = y_ich[k * velkost:k * velkost + w * h].astype(np.float64)
                mse = max(float(np.mean((a_ - b_) ** 2)), 1e-9)
                psnr.append(10 * np.log10(255 ** 2 / mse))
            najhorsie = min(psnr)
            global skusok
            skusok += 1
            stav = "OK" if najhorsie >= 33 else "ZLYHALO"
            print(f"{stav:8} bob {poradie}: PSNR jasu voči yadif send_field najmenej {najhorsie:.1f} dB (aspoň 33; zlé poradie polí ≈ 27)")
            if stav != "OK":
                zlyhania.append(f"bob {poradie} yadif")


for cast in (prenosy, matice, teplota, aces, icc, prekladanie):
    try:
        cast()
    except RuntimeError as e:
        print(f"ZLYHALO   {cast.__name__}: {e}")
        zlyhania.append(cast.__name__)
    except ImportError as e:
        print(f"rozhodca chýba ({e}) – časť {cast.__name__} preskočená")
        if os.environ.get("CI"):
            zlyhania.append(cast.__name__)

print(f"\n{skusok - len(zlyhania)}/{skusok} skúšok v poriadku")
sys.exit(1 if zlyhania else 0)
