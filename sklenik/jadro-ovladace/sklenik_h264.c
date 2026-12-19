// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * SKLENÍK – vlastný kodek H.264 (AVC) pre jadro VDEC_1 čipu Amlogic SM1 (S905X3), H310 (17. 12. 2026).
 *
 * Prečo: na 02 X96 Max Plus film H.264 1920 × 1080 ukazoval vodorovné pruhy a kocky, ktoré rastú a cyklicky
 * miznú (16. a 17. 12.), hoci denník hlásil chybnych=0. Kodek hlavného jadra (codec_h264.c) chyby mikrokódu
 * neodovzdá – príznak chyby snímky len vypíše ladiacim hlásením. Zmerané na SM1: bloky PCM s vypnutým odblokovaním
 * majú zlé spodné 4 riadky každého radu makroblokov (R242, 26.–27. 11.) a toky x264 High nie sú bitovo presné ani
 * v prvej snímke IDR (samomeranie 17. 12.). Vlastník rozhodol (22:14): riešiť vlastným kódom, ako HEVC
 * (sklenik_hevc.c).
 *
 * Krok 1 (tento súbor): vlastný kodek s tým istým mikrokódom g12a_h264.bin (linux-firmware; iný mikrokód H.264
 * pre VDEC_1 verejne nie je). Prepínač sklenik_h264 (predvolene vypnutý – kodek hlavného jadra ostáva) platí od
 * ďalšieho spustenia dekodéra, KLÍČ ho môže zapnúť len na skúšku. Navyše proti hlavnému jadru:
 *   - **počty chýb** – snímky s príznakom chyby mikrokódu a súčet chýb dekodéra za reláciu ako parametre modulu
 *     (sklenik_h264_snimok, sklenik_h264_chybnych, sklenik_h264_chyb_dekodera) a súhrn pri zastavení,
 *   - **pokus bez opravy chýb** mikrokódu (sklenik_h264_oprava = 0) – či kocky vznikajú ukrývaním chýb,
 *   - **pamäť pohybových vektorov** sa pri ďalšej zmene zdroja uvoľní (hlavné jadro ju alokuje znova bez
 *     uvoľnenia).
 *
 * Rozhranie mikrokódu (poštové registre AV_SCRATCH_x – z mapy registrov DOS a verejného ovládača, napísané nanovo):
 *   pred štartom  AV_SCRATCH_1 = adresa pracovnej pamäte − 0x1000000 (mikrokód posun pripočíta),
 *                 AV_SCRATCH_G = rozšírený mikrokód (20 KiB za hlavným), AV_SCRATCH_I = pamäť SEI,
 *                 AV_SCRATCH_F bity 4 a 7 = oprava chýb, MDEC_PIC_DC_THRESH = prahy výstupu
 *   prerušenie    AV_SCRATCH_0 bity 0–7 príkaz: 1 zmena zdroja, 2 snímky hotové (počet v bitoch 8–15),
 *                 6 vážna chyba, 7/8 nepodporovaná šírka/výška; AV_SCRATCH_D počet chýb dekodéra
 *   zmena zdroja  AV_SCRATCH_1: bity 0–7 šírka v MB, 8–23 počet MB, 24–30 počet referencií − 1;
 *                 AV_SCRATCH_6 orezanie (dole bity 0–7, vpravo 16–23); AV_SCRATCH_2/3 pomer strán
 *   pokračovanie  AV_SCRATCH_1/4 začiatok a koniec pamäte vektorov, AV_SCRATCH_0 = referencie << 24 |
 *                 buffrov << 16 | (referencie − 1) << 8; plátna snímok od ANC0_CANVAS_ADDR
 *   snímka        AV_SCRATCH_1 + 4·i: index buffra (bity 0–4), štruktúra (5–7), chyba (bit 9), posun v toku
 *                 (16–31, horná polovica v AV_SCRATCH_A + 4·(i/2)); vrátenie buffra AV_SCRATCH_7 alebo 8 = index + 1
 *
 * H323 (18. 12. 2026, posudok H320 časť 3) – päť poistiek, aby vlastný kodek neopakoval nálezy posudku HEVC (H314):
 *   1. súbeh pri zastavení: príznak zastavuje pod zámkom (vlákno prerušenia, pokračovanie aj strážca potom nič
 *      nerobia) a synchronize_irq pred uvoľnením pamätí – vlákno prerušenia už nesiahne na uvoľnený stav,
 *   2. stropy čísel z mikrokódu: najviac 16 snímok na prerušenie, index buffra pod počtom buffrov, najviac 16
 *      referencií (ITU-T H.264 A.3.1), rozmery v MB do najväčšieho obrazu formátu, orezanie menšie ako obraz,
 *   3. veľkosť buffra: obvod zapisuje celé rady makroblokov s krokom plátna – buffer, do ktorého sa nezmestia
 *      (orezanie 16 a viac riadkov), sa odmietne (amvdec_abort), aj neúspešné nastavenie plátien,
 *   4. 4 GiB toku: poloha v toku je 32-bitová; porovnanie so znamienkom je v spoločnej funkcii
 *      amvdec_dst_buf_done_offset (úprava H319 v sklenik-hevc.patch – tu sa NEOPAKUJE). Vlastný kodek k tomu maže
 *      značky staršie o viac ako 1 GiB toku (snímku už nedostanú; po 2 GiB by vyzerali ako značky z budúcnosti),
 *   5. chyby: snímka s príznakom chyby sa ohlási (poradie, buffer, poloha v toku – sklenik_h264_chybna
 *      a hlásenie jadra), neznámy príkaz mikrokódu sa spočíta a ohlási, strážca zaseknutia (vstup čaká, voľné
 *      buffre sú, prerušenie neprišlo 5 s) – sklenik_h264_zaseknuti; sklenik_h264_strazca = 2 reláciu aj preruší.
 * Chladnejšie: pamäť pohybových vektorov sa pri ďalšej zmene zdroja s rovnakou veľkosťou nealokuje znova.
 *
 * H331 (19. 12. 2026): odblokovanie v obvode nastavuje mikrokód sám podľa hlavičky rezu – tento kodek (ani kodek
 * hlavného jadra) nezapisuje ani jeden register odblokovania, preto sa chyba pri disable_deblocking_filter_idc 1
 * a 2 (zlé spodné 4 riadky radu makroblokov nad nefiltrovanou hranou) aj zlý prvý obraz po spustení dekodéra
 * obchádzajú v toku pred dekodérom (KLÍČ, sklenik/klic/src/obchadzka_h264.rs: prepis idc na 0 a rozbehová snímka)
 * – platí pre oba kodeky rovnako.
 *
 * Ďalšie kroky (návrh, H310): takt VDEC_1 podľa náročnosti filmu (tok, rozlíšenie, fps) s meraním tepla ako pri
 * HEVC; vlastná postupnosť konca toku (zatiaľ z kodeku hlavného jadra).
 */

#include <linux/interrupt.h>
#include <linux/jiffies.h>
#include <linux/ktime.h>
#include <linux/moduleparam.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/sizes.h>
#include <linux/slab.h>
#include <linux/workqueue.h>
#include <media/v4l2-mem2mem.h>
#include <media/videobuf2-dma-contig.h>

#include "vdec_helpers.h"
#include "dos_regs.h"
#include "codec_h264.h"
#include "sklenik_h264.h"

static bool sklenik_h264;
module_param(sklenik_h264, bool, 0644);
MODULE_PARM_DESC(sklenik_h264, "H310: vlastný kodek H.264 od ďalšieho spustenia dekodéra (0 = kodek hlavného jadra)");

static int sklenik_h264_oprava = 1;
module_param(sklenik_h264_oprava, int, 0644);
MODULE_PARM_DESC(sklenik_h264_oprava, "H310: oprava chýb mikrokódu (1 = ako hlavné jadro, 0 = bez opravy – pokus)");

/* počty poslednej relácie vlastného kodeku (len čítanie) */
static unsigned int sklenik_h264_snimok;
module_param(sklenik_h264_snimok, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_snimok, "H310: snímok vydaných v poslednej relácii vlastného kodeku");
static unsigned int sklenik_h264_chybnych;
module_param(sklenik_h264_chybnych, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_chybnych, "H310: snímok s príznakom chyby mikrokódu v poslednej relácii");
static unsigned int sklenik_h264_chyb_dekodera;
module_param(sklenik_h264_chyb_dekodera, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_chyb_dekodera, "H310: súčet chýb dekodéra (AV_SCRATCH_D) v poslednej relácii");

/* H323: poistky – počty poslednej relácie (len čítanie) a strážca */
static unsigned int sklenik_h264_chybna;
module_param(sklenik_h264_chybna, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_chybna, "H323: poradie poslednej snímky s príznakom chyby mikrokódu (od 1; 0 = žiadna)");
static unsigned int sklenik_h264_odmietnutych;
module_param(sklenik_h264_odmietnutych, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_odmietnutych, "H323: čísel mikrokódu mimo stropu (počet snímok, index buffra, neznámy príkaz)");
static unsigned int sklenik_h264_zaseknuti;
module_param(sklenik_h264_zaseknuti, uint, 0444);
MODULE_PARM_DESC(sklenik_h264_zaseknuti, "H323: koľkokrát strážca ohlásil zaseknutý dekodér v poslednej relácii");
static int sklenik_h264_strazca = 1;
module_param(sklenik_h264_strazca, int, 0644);
MODULE_PARM_DESC(sklenik_h264_strazca, "H323: strážca zaseknutia (0 = vypnutý, 1 = len hlási, 2 = hlási a preruší reláciu)");

#define SKL_EXT_MIKROKOD	(20 * SZ_1K)
#define SKL_PRACOVNA		0x1ee000
#define SKL_SEI			(8 * SZ_1K)
#define SKL_POSUN_PRACOVNEJ	0x1000000
#define SKL_MV_NA_MB		96

/* H323: stropy čísel z mikrokódu */
#define SKL_NAJVIAC_SNIMOK	16	/* snímok ohlásených jedným prerušením */
#define SKL_NAJVIAC_REFERENCII	16	/* ITU-T H.264 A.3.1: MaxDpbFrames najviac 16 */
#define SKL_NAJVIAC_BUFFROV	32	/* index buffra má 5 bitov, sess->fw_idx_to_vb2_idx 32 miest */
#define SKL_KROK_PLATNA		32	/* amvdec_set_canvases: šírka plátna zarovnaná na 32 */
/* H323: strážca zaseknutia */
#define SKL_STRAZCA_KROK_MS	2000
#define SKL_STRAZCA_TICHO_MS	5000
#define SKL_STRAZCA_VSTUP	4	/* toľko paketov musí čakať za poslednou vydanou snímkou */
/* H323: značka staršia o toľko bajtov toku svoju snímku už nedostane; krok polohy, ktorému sa ešte verí */
#define SKL_STARA_ZNACKA	SZ_1G
#define SKL_KROK_POLOHY		SZ_64M

/* príkazy mikrokódu (AV_SCRATCH_0 bity 0–7) */
#define PR_MASKA		GENMASK(7, 0)
#define PR_ZMENA_ZDROJA		1
#define PR_SNIMKY		2
#define PR_VAZNA_CHYBA		6
#define PR_SIRKA		7
#define PR_VYSKA		8

/* stav vydanej snímky */
#define SN_INDEX		GENMASK(4, 0)
#define SN_STRUKTURA_BIT	5
#define SN_STRUKTURA		GENMASK(2, 0)
#define SN_CHYBA		BIT(9)
#define SN_POSUN_BIT		16
#define SN_POSUN		GENMASK(15, 0)
#define STRUKTURA_HORNE_DOLNE	5
#define STRUKTURA_DOLNE_HORNE	6

#define OPRAVA_CHYB		(BIT(4) | BIT(7))
#define OPRAVA_MASKA		GENMASK(5, 2)
#define SEI_PRIPRAVENE		BIT(15)

struct skl_h264 {
	void *ext_vaddr;
	dma_addr_t ext_paddr;
	void *prac_vaddr;
	dma_addr_t prac_paddr;
	void *sei_vaddr;
	dma_addr_t sei_paddr;
	void *mv_vaddr;
	dma_addr_t mv_paddr;
	u32 mv_velkost;
	u32 mb_sirka;
	u32 mb_vyska;
	u32 referencii;
	u32 snimok;
	u32 chybnych;
	u32 chyb;
	ktime_t start;
	/*
	 * H323: zámok stavu – vlákno prerušenia, pokračovanie (resume) a strážca. Nedrží sa cez amvdec_src_change
	 * (tá volá resume toho istého kodeku).
	 */
	struct mutex zamok;
	/* H323: dekodér sa zastavuje – nastaví sa pod zámkom ako prvý krok skl_stop; odvtedy nikto nič nerobí */
	bool zastavuje;
	/* zmena zdroja ohlásená, mikrokód čaká na pokračovanie (strážca vtedy mlčí) */
	bool caka_pokracovanie;
	int irq;
	u32 buffrov;
	u32 odmietnutych;
	/* poloha v toku poslednej vydanej snímky (strážca, staré značky) */
	u32 posledny_posun;
	bool posun_plati;
	struct amvdec_session *sess;
	struct delayed_work strazca;
	bool zaseknute;
	u32 zaseknuti;
};

/*
 * Kodek tejto relácie: jadro VDEC_1 má naraz jednu reláciu (core->cur_sess), prepínač sa prečíta pri nahratí
 * mikrokódu (prvý krok každého spustenia) a platí pre všetky ďalšie volania až do ďalšieho spustenia.
 */
static bool skl_vlastny;

/* Pomer strán vzorky z aspect_ratio_idc (ITU-T H.264, tabuľka E-1). */
static const struct v4l2_fract skl_pomery[] = {
	{ 1, 1 }, { 1, 1 }, { 12, 11 }, { 10, 11 }, { 16, 11 }, { 40, 33 }, { 24, 11 }, { 20, 11 }, { 32, 11 },
	{ 80, 33 }, { 18, 11 }, { 15, 11 }, { 64, 33 }, { 160, 99 }, { 4, 3 }, { 3, 2 }, { 2, 1 },
};

static void skl_uvolni(struct amvdec_core *core, void **vaddr, dma_addr_t paddr, size_t velkost)
{
	if (*vaddr)
		dma_free_coherent(core->dev, velkost, *vaddr, paddr);
	*vaddr = NULL;
}

static void skl_odmietni(struct skl_h264 *h)
{
	h->odmietnutych++;
	WRITE_ONCE(sklenik_h264_odmietnutych, h->odmietnutych);
}

/*
 * H323 (poistka 4): značky staršie o viac ako 1 GiB toku svoju snímku už nedostanú (paket bez snímky, snímka
 * zahodená mikrokódom, druhé pole v samostatnom pakete). Spoločné hľadanie ich nikdy nemaže a po 2 GiB by
 * pri porovnaní so znamienkom vyzerali ako značky z budúcnosti – 32 snímok bez času za každú. Maže sa len vtedy,
 * keď poloha nadväzuje na predošlú (pokazenej polohe z mikrokódu sa neverí).
 */
static void skl_stare_znacky(struct amvdec_session *sess, struct skl_h264 *h, u32 posun)
{
	struct amvdec_timestamp *z, *n;
	unsigned long flags;
	int zmazanych = 0;

	if (!h->posun_plati || posun - h->posledny_posun > SKL_KROK_POLOHY)
		return;
	spin_lock_irqsave(&sess->ts_spinlock, flags);
	list_for_each_entry_safe(z, n, &sess->timestamps, list) {
		if ((s32)(z->offset - posun) >= -(s32)SKL_STARA_ZNACKA)
			continue;
		list_del(&z->list);
		kfree(z);
		zmazanych++;
	}
	spin_unlock_irqrestore(&sess->ts_spinlock, flags);
	if (zmazanych)
		atomic_sub(zmazanych, &sess->esparser_queued_bufs);
}

/* Počet paketov vstupu, ktoré čakajú za poslednou vydanou snímkou (bez nej všetky). */
static u32 skl_caka_vstup(struct amvdec_session *sess, struct skl_h264 *h)
{
	struct amvdec_timestamp *z;
	unsigned long flags;
	u32 pocet = 0;

	spin_lock_irqsave(&sess->ts_spinlock, flags);
	list_for_each_entry(z, &sess->timestamps, list)
		if (!h->posun_plati || (s32)(z->offset - h->posledny_posun) > 0)
			pocet++;
	spin_unlock_irqrestore(&sess->ts_spinlock, flags);
	return pocet;
}

/*
 * H323 (poistka 5): strážca zaseknutia. Dekodér stojí, keď 5 s neprišlo prerušenie, hoci vstup čaká (za poslednou
 * vydanou snímkou je o SKL_STRAZCA_VSTUP paketov viac, ako môže dekodér držať dekódovaných a nevydaných –
 * referencie + 1) a ovládač má viac buffrov, ako môže dekodér držať nevydaných (pri pauze program buffre nevracia,
 * pri konci toku sa nehodnotí). Nesiaha na registre (po vypnutí napájania by nemal na čo) – len na stav relácie.
 * Je to odhad, nie dôkaz (tok s dvoma paketmi na snímku nechá značky navyše) – predvolene preto iba hlási.
 */
static void skl_strazca(struct work_struct *praca)
{
	struct skl_h264 *h = container_of(to_delayed_work(praca), struct skl_h264, strazca);
	struct amvdec_session *sess = h->sess;
	int rezim = READ_ONCE(sklenik_h264_strazca);
	bool prerusit = false;

	mutex_lock(&h->zamok);
	if (h->zastavuje) {
		mutex_unlock(&h->zamok);
		return;
	}
	if (rezim > 0 && !h->zaseknute && !h->caka_pokracovanie && h->buffrov && !sess->should_stop &&
	    !sess->sklenik_stop &&
	    time_is_before_jiffies64(sess->last_irq_jiffies + msecs_to_jiffies(SKL_STRAZCA_TICHO_MS))) {
		u32 vstup = skl_caka_vstup(sess, h);
		u32 volne = v4l2_m2m_num_dst_bufs_ready(sess->m2m_ctx);

		if (vstup >= h->referencii + 1 + SKL_STRAZCA_VSTUP && volne >= h->referencii + 2) {
			h->zaseknute = true;
			h->zaseknuti++;
			WRITE_ONCE(sklenik_h264_zaseknuti, h->zaseknuti);
			dev_err(sess->core->dev,
				"sklenik-h264: dekodér stojí – %u ms bez prerušenia, vstup čaká (%u paketov), buffrov v ovládači %u z %u, vydaných snímok %u\n",
				jiffies_to_msecs(get_jiffies_64() - sess->last_irq_jiffies), vstup, volne,
				h->buffrov, h->snimok);
			prerusit = rezim >= 2;
		}
	}
	if (prerusit)
		amvdec_abort(sess);
	else
		schedule_delayed_work(&h->strazca, msecs_to_jiffies(SKL_STRAZCA_KROK_MS));
	mutex_unlock(&h->zamok);
}

static int skl_nahraj_mikrokod(struct amvdec_session *sess, const u8 *data, u32 len)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h;

	if (len < SKL_EXT_MIKROKOD)
		return -EINVAL;
	h = kzalloc(sizeof(*h), GFP_KERNEL);
	if (!h)
		return -ENOMEM;
	h->ext_vaddr = dma_alloc_coherent(core->dev, SKL_EXT_MIKROKOD, &h->ext_paddr, GFP_KERNEL);
	if (!h->ext_vaddr) {
		kfree(h);
		return -ENOMEM;
	}
	memcpy(h->ext_vaddr, data, SKL_EXT_MIKROKOD);
	mutex_init(&h->zamok);
	INIT_DELAYED_WORK(&h->strazca, skl_strazca);
	h->sess = sess;
	/* H323: číslo prerušenia dekodéra – skl_stop naň pred uvoľnením pamätí počká */
	h->irq = platform_get_irq_byname_optional(to_platform_device(core->dev), "vdec");
	sess->priv = h;
	return 0;
}

static int skl_start(struct amvdec_session *sess)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;
	u32 posun, oprava;

	h->prac_vaddr = dma_alloc_coherent(core->dev, SKL_PRACOVNA, &h->prac_paddr, GFP_KERNEL);
	if (!h->prac_vaddr)
		return -ENOMEM;
	h->sei_vaddr = dma_alloc_coherent(core->dev, SKL_SEI, &h->sei_paddr, GFP_KERNEL);
	if (!h->sei_vaddr)
		return -ENOMEM;

	amvdec_write_dos_bits(core, POWER_CTL_VLD, BIT(9) | BIT(6));
	posun = h->prac_paddr - SKL_POSUN_PRACOVNEJ;
	amvdec_write_dos(core, AV_SCRATCH_1, posun);
	amvdec_write_dos(core, AV_SCRATCH_G, h->ext_paddr);
	amvdec_write_dos(core, AV_SCRATCH_I, h->sei_paddr - posun);
	oprava = READ_ONCE(sklenik_h264_oprava) ? OPRAVA_CHYB : 0;
	amvdec_write_dos(core, AV_SCRATCH_F, (amvdec_read_dos(core, AV_SCRATCH_F) & ~OPRAVA_MASKA) | oprava);
	amvdec_write_dos(core, MDEC_PIC_DC_THRESH, 0x404038aa);

	h->start = ktime_get();
	WRITE_ONCE(sklenik_h264_snimok, 0);
	WRITE_ONCE(sklenik_h264_chybnych, 0);
	WRITE_ONCE(sklenik_h264_chyb_dekodera, 0);
	WRITE_ONCE(sklenik_h264_chybna, 0);
	WRITE_ONCE(sklenik_h264_odmietnutych, 0);
	WRITE_ONCE(sklenik_h264_zaseknuti, 0);
	dev_info(core->dev, "sklenik-h264: vlastný kodek H.264 (H310, poistky H323), oprava chýb %s\n",
		 oprava ? "áno" : "nie");
	schedule_delayed_work(&h->strazca, msecs_to_jiffies(SKL_STRAZCA_KROK_MS));
	return 0;
}

static int skl_stop(struct amvdec_session *sess)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;

	if (!h)
		return 0;
	/*
	 * H323 (poistka 1, ako H314 K4 pri HEVC): pamäte sa uvoľnia až vtedy, keď na ne nikto nesiaha.
	 *   1. príznak zastavuje pod zámkom – vlákno prerušenia, pokračovanie ani strážca odteraz nič nezačnú,
	 *   2. počkať na vlákno prerušenia (vdec_1 už prerušenie zamaskoval a procesor mikrokódu zastavil, ale
	 *      vlákno mohlo ešte bežať alebo čakať na zámok),
	 *   3. zrušiť strážcu (sám sa po príznaku neplánuje).
	 */
	mutex_lock(&h->zamok);
	h->zastavuje = true;
	mutex_unlock(&h->zamok);
	if (h->irq > 0)
		synchronize_irq(h->irq);
	cancel_delayed_work_sync(&h->strazca);
	dev_info(core->dev,
		 "sklenik-h264: %u snímok, s chybou %u, chýb dekodéra %u, %lld ms, %ux%u MB, referencií %u, odmietnutých čísel %u, zaseknutí %u\n",
		 h->snimok, h->chybnych, h->chyb, ktime_ms_delta(ktime_get(), h->start), h->mb_sirka, h->mb_vyska,
		 h->referencii, h->odmietnutych, h->zaseknuti);
	skl_uvolni(core, &h->ext_vaddr, h->ext_paddr, SKL_EXT_MIKROKOD);
	skl_uvolni(core, &h->prac_vaddr, h->prac_paddr, SKL_PRACOVNA);
	skl_uvolni(core, &h->mv_vaddr, h->mv_paddr, h->mv_velkost);
	skl_uvolni(core, &h->sei_vaddr, h->sei_paddr, SKL_SEI);
	mutex_destroy(&h->zamok);
	return 0;
}

static void skl_pomer_stran(struct amvdec_session *sess)
{
	struct amvdec_core *core = sess->core;
	u32 info = amvdec_read_dos(core, AV_SCRATCH_2);
	u32 idc = (info >> 16) & 0xff;

	if (!(info & BIT(0)))
		return;
	if (idc == 255) {
		/* Extended_SAR: sar_width v dolných, sar_height v horných 16 bitoch */
		u32 sar = amvdec_read_dos(core, AV_SCRATCH_3);

		sess->pixelaspect.numerator = sar & 0xffff;
		sess->pixelaspect.denominator = sar >> 16;
		return;
	}
	if (idc < ARRAY_SIZE(skl_pomery))
		sess->pixelaspect = skl_pomery[idc];
}

/*
 * Zmena zdroja (pod zámkom): rozmery a počet referencií z mikrokódu s kontrolou stropov (H323, poistka 2).
 * Vráti true a rozmery obrazu, keď sa má ohlásiť; false = relácia prerušená.
 */
static bool skl_zmena_zdroja(struct amvdec_session *sess, u32 *sirka, u32 *vyska)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;
	u32 info = amvdec_read_dos(core, AV_SCRATCH_1);
	u32 orezanie = amvdec_read_dos(core, AV_SCRATCH_6);
	u32 mb_spolu = (info >> 8) & 0xffff;
	u32 mb_sirka = info & 0xff;
	u32 referencii = ((info >> 24) & 0x7f) + 1;
	u32 vpravo = (orezanie >> 16) & 0xff;
	u32 dole = orezanie & 0xff;
	u32 mb_vyska;

	if (!mb_sirka || !mb_spolu) {
		dev_err(core->dev, "sklenik-h264: mikrokód hlási nulové rozmery (%08x)\n", info);
		goto zle;
	}
	mb_vyska = mb_spolu / mb_sirka;
	/* stropy: obraz najviac ako formát (3840 × 2160), referencií najviac 16, orezanie menšie ako obraz */
	if (!mb_vyska || mb_sirka * 16 > ALIGN(sess->fmt_out->max_width, 16) ||
	    mb_vyska * 16 > ALIGN(sess->fmt_out->max_height, 16) || referencii > SKL_NAJVIAC_REFERENCII ||
	    vpravo >= mb_sirka * 16 || dole >= mb_vyska * 16) {
		dev_err(core->dev,
			"sklenik-h264: čísla mikrokódu mimo stropu – %ux%u MB, referencií %u, orezanie %u/%u (%08x %08x)\n",
			mb_sirka, mb_vyska, referencii, vpravo, dole, info, orezanie);
		goto zle;
	}
	h->mb_sirka = mb_sirka;
	h->mb_vyska = mb_vyska;
	h->referencii = referencii;
	h->caka_pokracovanie = true;
	sess->keyframe_found = 1;
	skl_pomer_stran(sess);
	*sirka = mb_sirka * 16 - vpravo;
	*vyska = mb_vyska * 16 - dole;
	return true;
zle:
	skl_odmietni(h);
	amvdec_abort(sess);
	return false;
}

/*
 * H323 (poistka 3): obvod zapisuje snímku po celých radoch makroblokov s krokom plátna (šírka zarovnaná na 32).
 * Pri 1080p (1088 riadkov) sa to do buffra zmestí; pri orezaní o 16 a viac riadkov alebo stĺpcov nie.
 */
static bool skl_buffre_stacia(struct amvdec_session *sess, struct skl_h264 *h)
{
	struct v4l2_m2m_buffer *buf;
	u32 krok = ALIGN(sess->width, SKL_KROK_PLATNA);
	u32 jas = krok * h->mb_vyska * 16;

	if (krok < h->mb_sirka * 16) {
		dev_err(sess->core->dev, "sklenik-h264: plátno %u bodov je užšie ako %u makroblokov\n", krok,
			h->mb_sirka);
		return false;
	}
	v4l2_m2m_for_each_dst_buf(sess->m2m_ctx, buf) {
		struct vb2_buffer *vb = &buf->vb.vb2_buf;

		if (vb->num_planes < 2 || vb2_plane_size(vb, 0) < jas || vb2_plane_size(vb, 1) < jas / 2) {
			dev_err(sess->core->dev,
				"sklenik-h264: buffer %u je menší (%lu + %lu B) ako celé rady makroblokov (%u + %u B)\n",
				vb->index, vb2_plane_size(vb, 0), vb->num_planes < 2 ? 0 : vb2_plane_size(vb, 1),
				jas, jas / 2);
			return false;
		}
	}
	return true;
}

static void skl_pokracuj(struct amvdec_session *sess)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;
	u32 mb, velkost;

	if (!h)
		return;
	mutex_lock(&h->zamok);
	if (h->zastavuje)
		goto von;
	if (!h->mb_sirka || !h->mb_vyska || !h->referencii || !sess->num_dst_bufs ||
	    sess->num_dst_bufs > SKL_NAJVIAC_BUFFROV) {
		dev_err(core->dev, "sklenik-h264: pokračovanie bez rozmerov alebo s %u bufframi\n",
			sess->num_dst_bufs);
		goto zle;
	}
	if (amvdec_set_canvases(sess, (u32[]){ ANC0_CANVAS_ADDR, 0 }, (u32[]){ 24, 0 })) {
		dev_err(core->dev, "sklenik-h264: plátna snímok sa nenastavili\n");
		goto zle;
	}
	if (!skl_buffre_stacia(sess, h))
		goto zle;
	mb = ALIGN(h->mb_sirka, 4) * ALIGN(h->mb_vyska, 4);
	velkost = mb * SKL_MV_NA_MB * h->referencii;
	if (h->mv_vaddr && h->mv_velkost == velkost) {
		/* H323: ďalšia zmena zdroja s rovnakou veľkosťou – tá istá pamäť vektorov, len vynulovaná */
		memset(h->mv_vaddr, 0, velkost);
	} else {
		skl_uvolni(core, &h->mv_vaddr, h->mv_paddr, h->mv_velkost);
		h->mv_velkost = velkost;
		h->mv_vaddr = dma_alloc_coherent(core->dev, h->mv_velkost, &h->mv_paddr, GFP_KERNEL);
		if (!h->mv_vaddr) {
			dev_err(core->dev, "sklenik-h264: pamäť vektorov %u B sa nedala alokovať\n", velkost);
			goto zle;
		}
	}
	h->buffrov = sess->num_dst_bufs;
	h->caka_pokracovanie = false;
	h->zaseknute = false;
	amvdec_write_dos(core, AV_SCRATCH_1, h->mv_paddr);
	amvdec_write_dos(core, AV_SCRATCH_4, h->mv_paddr + h->mv_velkost);
	amvdec_write_dos(core, AV_SCRATCH_0,
			 (h->referencii << 24) | (h->buffrov << 16) | ((h->referencii - 1) << 8));
von:
	mutex_unlock(&h->zamok);
	return;
zle:
	skl_odmietni(h);
	mutex_unlock(&h->zamok);
	amvdec_abort(sess);
}

static void skl_snimky(struct amvdec_session *sess, u32 stav)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;
	u32 chyb = amvdec_read_dos(core, AV_SCRATCH_D);
	u32 pocet = (stav >> 8) & 0xff;
	u32 i;

	/* H323 (poistka 2): viac snímok, ako je poštových registrov – zvyšok sa nečíta */
	if (pocet > SKL_NAJVIAC_SNIMOK) {
		skl_odmietni(h);
		dev_warn_ratelimited(core->dev, "sklenik-h264: mikrokód hlási %u snímok naraz, strop %u\n", pocet,
				     SKL_NAJVIAC_SNIMOK);
		pocet = SKL_NAJVIAC_SNIMOK;
	}

	if (chyb) {
		h->chyb += chyb;
		WRITE_ONCE(sklenik_h264_chyb_dekodera, h->chyb);
		/* rovnaké slová ako hlavné jadro – KLÍČ ich počíta vo FILM_JADRO_VDEC */
		dev_warn_ratelimited(core->dev, "sklenik-h264: decoder error(s) happened, count %u\n", chyb);
		amvdec_write_dos(core, AV_SCRATCH_D, 0);
	}
	for (i = 0; i < pocet; i++) {
		u32 s = amvdec_read_dos(core, AV_SCRATCH_1 + i * 4);
		u32 struktura = (s >> SN_STRUKTURA_BIT) & SN_STRUKTURA;
		u32 vyssi = amvdec_read_dos(core, AV_SCRATCH_A + (i / 2) * 4);
		u32 posun = (s >> SN_POSUN_BIT) & SN_POSUN;
		u32 pole = V4L2_FIELD_NONE;

		/* horná polovica posunu v toku: nepárna snímka v horných, párna v dolných 16 bitoch */
		posun |= (i & 1) ? (vyssi & 0xffff0000) : ((vyssi & 0xffff) << 16);
		/* H323 (poistka 2): index mimo buffrov relácie – snímka sa nevydá (inak by sa vydal cudzí buffer) */
		if ((s & SN_INDEX) >= h->buffrov) {
			skl_odmietni(h);
			dev_warn_ratelimited(core->dev, "sklenik-h264: index buffra %u mimo %u buffrov (%08x)\n",
					     (u32)(s & SN_INDEX), h->buffrov, s);
			continue;
		}
		if (s & SN_CHYBA) {
			h->chybnych++;
			WRITE_ONCE(sklenik_h264_chybnych, h->chybnych);
			/* H323 (poistka 5): chybná snímka sa ohlási – poradie od 1, buffer, poloha v toku */
			WRITE_ONCE(sklenik_h264_chybna, h->snimok + 1);
			dev_warn_ratelimited(core->dev,
					     "sklenik-h264: frame error, snímka %u, buffer %u, poloha v toku %08x\n",
					     h->snimok + 1, (u32)(s & SN_INDEX), posun);
		}
		if (struktura == STRUKTURA_HORNE_DOLNE)
			pole = V4L2_FIELD_INTERLACED_TB;
		else if (struktura == STRUKTURA_DOLNE_HORNE)
			pole = V4L2_FIELD_INTERLACED_BT;
		h->snimok++;
		WRITE_ONCE(sklenik_h264_snimok, h->snimok);
		skl_stare_znacky(sess, h, posun);
		h->posledny_posun = posun;
		h->posun_plati = true;
		amvdec_dst_buf_done_idx(sess, s & SN_INDEX, posun, pole);
	}
}

static irqreturn_t skl_isr_vlakno(struct amvdec_session *sess)
{
	struct amvdec_core *core = sess->core;
	struct skl_h264 *h = sess->priv;
	u32 stav, prikaz, sirka = 0, vyska = 0;
	bool zmena = false;

	if (!h)
		return IRQ_HANDLED;
	mutex_lock(&h->zamok);
	/* H323 (poistka 1): dekodér sa zastavuje – na registre ani na stav sa už nesiaha */
	if (h->zastavuje)
		goto von;
	h->zaseknute = false;
	stav = amvdec_read_dos(core, AV_SCRATCH_0);
	prikaz = stav & PR_MASKA;

	switch (prikaz) {
	case 0:
		break;
	case PR_ZMENA_ZDROJA:
		zmena = skl_zmena_zdroja(sess, &sirka, &vyska);
		if (!zmena)
			goto von;
		break;
	case PR_SNIMKY:
		skl_snimky(sess, stav);
		break;
	case PR_VAZNA_CHYBA:
		dev_err(core->dev, "sklenik-h264: vážna chyba mikrokódu\n");
		amvdec_abort(sess);
		goto von;
	case PR_SIRKA:
	case PR_VYSKA:
		dev_err(core->dev, "sklenik-h264: nepodporovaná %s %u\n", prikaz == PR_SIRKA ? "šírka" : "výška",
			(amvdec_read_dos(core, AV_SCRATCH_1) + 1) * 16);
		amvdec_abort(sess);
		goto von;
	default:
		/* H323 (poistka 5): neznámy príkaz sa neignoruje potichu */
		skl_odmietni(h);
		dev_warn_ratelimited(core->dev, "sklenik-h264: neznámy príkaz mikrokódu %u (%08x)\n", prikaz, stav);
		break;
	}
	/* príkaz vybavený (zmena zdroja sa potvrdí až zápisom v skl_pokracuj) */
	if (prikaz && prikaz != PR_ZMENA_ZDROJA)
		amvdec_write_dos(core, AV_SCRATCH_0, 0);
	/* údaje SEI sa nepoužívajú – mikrokód môže pokračovať */
	if (amvdec_read_dos(core, AV_SCRATCH_J) & SEI_PRIPRAVENE)
		amvdec_write_dos(core, AV_SCRATCH_J, 0);
von:
	mutex_unlock(&h->zamok);
	/*
	 * Ohlásenie zmeny zdroja mimo zámku: amvdec_src_change môže hneď zavolať pokračovanie (skl_pokracuj), ktoré
	 * si zámok berie samo. Dekodér sa medzitým nemôže uvoľniť – skl_stop čaká na toto vlákno (synchronize_irq).
	 * Dekodér drží referencie a ešte 5 snímok (poradie zobrazenia, výstup).
	 */
	if (zmena)
		amvdec_src_change(sess, sirka, vyska, h->referencii + 5);
	return IRQ_HANDLED;
}

/* ---------- prepínanie medzi vlastným kodekom a kodekom hlavného jadra ---------- */

static int skl_h264_nahraj(struct amvdec_session *sess, const u8 *data, u32 len)
{
	skl_vlastny = READ_ONCE(sklenik_h264);
	return skl_vlastny ? skl_nahraj_mikrokod(sess, data, len) :
			     codec_h264_ops.load_extended_firmware(sess, data, len);
}

static int skl_h264_start(struct amvdec_session *sess)
{
	return skl_vlastny ? skl_start(sess) : codec_h264_ops.start(sess);
}

static int skl_h264_stop(struct amvdec_session *sess)
{
	return skl_vlastny ? skl_stop(sess) : codec_h264_ops.stop(sess);
}

static int skl_h264_moze_vratit(struct amvdec_core *core)
{
	/* mikrokód prijme vrátený buffer, keď je voľný aspoň jeden z poštových registrov 7 a 8 */
	if (!skl_vlastny)
		return codec_h264_ops.can_recycle(core);
	return !amvdec_read_dos(core, AV_SCRATCH_7) || !amvdec_read_dos(core, AV_SCRATCH_8);
}

static void skl_h264_vrat(struct amvdec_core *core, u32 index)
{
	if (!skl_vlastny) {
		codec_h264_ops.recycle(core, index);
		return;
	}
	if (!amvdec_read_dos(core, AV_SCRATCH_7))
		amvdec_write_dos(core, AV_SCRATCH_7, index + 1);
	else
		amvdec_write_dos(core, AV_SCRATCH_8, index + 1);
}

static void skl_h264_pokracuj(struct amvdec_session *sess)
{
	if (skl_vlastny)
		skl_pokracuj(sess);
	else
		codec_h264_ops.resume(sess);
}

static const u8 *skl_h264_koniec(u32 *len)
{
	/* krok 1: postupnosť konca toku z kodeku hlavného jadra (vlastná – ďalší krok) */
	return codec_h264_ops.eos_sequence(len);
}

static irqreturn_t skl_h264_isr(struct amvdec_session *sess)
{
	if (!skl_vlastny)
		return codec_h264_ops.isr(sess);
	amvdec_write_dos(sess->core, ASSIST_MBOX1_CLR_REG, 1);
	return IRQ_WAKE_THREAD;
}

static irqreturn_t skl_h264_isr_vlakno(struct amvdec_session *sess)
{
	return skl_vlastny ? skl_isr_vlakno(sess) : codec_h264_ops.threaded_isr(sess);
}

struct amvdec_codec_ops sklenik_h264_ops = {
	.start = skl_h264_start,
	.stop = skl_h264_stop,
	.load_extended_firmware = skl_h264_nahraj,
	.isr = skl_h264_isr,
	.threaded_isr = skl_h264_isr_vlakno,
	.can_recycle = skl_h264_moze_vratit,
	.recycle = skl_h264_vrat,
	.eos_sequence = skl_h264_koniec,
	.resume = skl_h264_pokracuj,
};
