// SPDX-License-Identifier: GPL-2.0-only OR Apache-2.0
/*
 * SKLENÍK – takt obvodu obrazu VPU podľa potreby (R166), Amlogic G12A/SM1 (S905X3).
 *
 * Hlavné jadro nastaví takt VPU raz pri štarte na 666 MHz a nechá ho bežať stále – aj pri obraze
 * Full HD @ 24 Hz, aj pri vypnutom obraze. Takt VPU v čipe má dve rovnocenné cesty (vpu_0 a vpu_1) a
 * prepínač medzi nimi, ktorý mení cestu bez zákmitu. Tento ovládač nastaví voľnú cestu na nový takt a
 * prepne na ňu – obraz beží ďalej. KLÍČ zapisuje takt podľa režimu (Full HD 333 MHz, 4K 666 MHz) a pri
 * vypnutom obraze takt „zaparkuje“ (≈ 51 MHz) – registre ostanú dostupné, nič sa nemusí znovu nastavovať.
 *
 * Rozhranie: /sys/bus/platform/devices/sklenik-vpu/takt_mhz (čítanie: skutočný takt, zápis: želaný).
 *
 * H281 (16. 12. 2026) – len S905X3 (amlogic,sm1):
 *   pamat_vypnuta (0/1) – pamäte SRAM blokov obvodu obrazu, ktoré ORCHIDEA nepoužíva (Dolby Vision, odstraňovač
 *     prekladania DI, druhá rovina videa VD2, OSD3/4, TCON, LDIM, VDIN, VIU2, AFBC, LUT3D, zápis AXI …). Hlavné jadro
 *     ich zapne všetky (meson-ee-pwrc pri zapnutí domény VPU zapíše 0 do HHI_VPU_MEM_PD_REG0–4) a výrobca ich
 *     vypína po blokoch (jadro Amlogic 4.9, vpu_ctrl.h, tabuľka vpu_mem_pd_sm1 – použitá len ako popis bitov).
 *     Pri štarte sa NEMENÍ NIČ; zápis 1 pamäte vypne (pôvodné bity si zapamätá), zápis 0 ich vráti. Zapína ich
 *     KLÍČ – najprv len nočný tepelný pokus, ako predvolené až po overení obrazu na televízore.
 *     Používané bloky (OSD1, VD1, škálovače, VENCP, RDMA, arbiter) a nejasné (OSD2, SRSCL, SHARP, DS, VENCI) sa
 *     nemenia nikdy.
 *   napatie_ee (len čítanie) – surová strieda PWM_AO_B, ktorou zavádzač nastavil napätie VDDEE (obvod obrazu,
 *     dekodér, radič pamäte): „vysoko nízko“ v taktoch PWM. Prevod na volty závisí od dosky (odporový delič);
 *     slúži na meranie rezervy napätia (H281), nič sa nezapisuje.
 * Vlastný kód projektu ORCHIDEA/SKLENÍK.
 */
#include <linux/clk.h>
#include <linux/device.h>
#include <linux/io.h>
#include <linux/kernel.h>
#include <linux/mfd/syscon.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/of.h>
#include <linux/of_address.h>
#include <linux/platform_device.h>
#include <linux/regmap.h>

#define NAJMENEJ_MHZ	24
#define NAJVIAC_MHZ	667

struct sklenik_vpu {
	struct clk *vpu;	/* prepínač ciest */
	struct clk *cesta[2];	/* vpu_0, vpu_1 (brány) */
	struct clk *vyber[2];	/* vpu_0_sel, vpu_1_sel */
	struct clk *zdroj[3];	/* fclk_div3, fclk_div4, fclk_div5 (posledné dva nepovinné) */
	struct mutex zamok;
	unsigned int prepnuti;
	/* H281: regmap systémového radiča HHI (len S905X3), pôvodné bity pamätí a stav */
	struct regmap *hhi;
	u32 pamat_povodne[5];
	bool pamat_vypnuta;
	void __iomem *pwm_ao_ab;
};

/*
 * H281: nepoužité pamäte obvodu obrazu S905X3 – (register HHI v bajtoch, maska); bit 1 = pamäť vypnutá.
 * REG0 0x104: VD2 6-7, VDIN0/1 16-19, AFBC_DEC1 22-23, DI_SCALE/DI_PRE/DI_POST 24-29
 * REG1 0x108: VIU2 0-3, VKSTONE 4-5, DOLBY_CORE3/1A/2 6-11, AFBC_DEC 16-17, VD2_SCALE 18-19, VENCL 22-23,
 *             LC_STTS 26-27, LDIM_STTS 28-29, VD2_OSD2_SCALE 30-31
 * REG2 0x134: VIU_WM 0-1, TCON 2-3, OSD3/OSD4 4-7, MALI_AFBCD 8-9, OSD_BLD34 12-13, PRIME_DOLBY_RAM 14-15,
 *             VD2_OFIFO 16-17, LUT3D 20-21, VIU2 22-23
 * REG3 0x10c: TCON (celý), REG4 0x110: AXI_WR0/1 0-3
 */
static const struct {
	unsigned int reg;
	u32 maska;
} sklenik_vpu_pamate[5] = {
	{ 0x41 << 2, 0x3fcf00c0 },
	{ 0x42 << 2, 0xfccf0fff },
	{ 0x4d << 2, 0x00f3f3ff },
	{ 0x43 << 2, 0xffffffff },
	{ 0x44 << 2, 0x0000000f },
};

/* najlepší zdroj a takt: najvyšší zdroj/deliteľ ≤ hz (deliteľ 1 až 128) */
static unsigned long sklenik_vpu_vyber(struct sklenik_vpu *v, unsigned long hz, int *zdroj)
{
	unsigned long najlepsi = 0;
	int i;

	for (i = 0; i < ARRAY_SIZE(v->zdroj); i++) {
		unsigned long r, d, t;

		if (!v->zdroj[i])
			continue;
		r = clk_get_rate(v->zdroj[i]);
		if (!r)
			continue;
		d = clamp_t(unsigned long, DIV_ROUND_UP(r, hz), 1, 128);
		t = r / d;
		if (t <= hz && t > najlepsi) {
			najlepsi = t;
			*zdroj = i;
		}
	}
	return najlepsi;
}

static int sklenik_vpu_nastav(struct device *dev, struct sklenik_vpu *v, unsigned long hz)
{
	struct clk *rodic = clk_get_parent(v->vpu);
	int aktivna = clk_is_match(rodic, v->cesta[1]) ? 1 : 0;
	int volna = 1 - aktivna;
	int zdroj = 0;
	unsigned long takt = sklenik_vpu_vyber(v, hz, &zdroj);
	int ret;

	if (!takt)
		return -ERANGE;
	/* voľná cesta: zdroj a deliteľ podľa želaného taktu */
	ret = clk_set_parent(v->vyber[volna], v->zdroj[zdroj]);
	if (ret)
		return ret;
	ret = clk_set_rate(v->cesta[volna], takt);
	if (ret)
		return ret;
	/* prepnutie bez zákmitu – jadro samo zapne novú cestu pred prepnutím a starú potom vypne */
	ret = clk_set_parent(v->vpu, v->cesta[volna]);
	if (ret)
		return ret;
	v->prepnuti++;
	dev_dbg(dev, "takt VPU %lu Hz (cesta %d, zdroj %d)\n", clk_get_rate(v->vpu), volna, zdroj);
	return 0;
}

static ssize_t takt_mhz_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);

	/* celé MHz nadol: 666,7 → 666, 333,3 → 333 (tak ich zapisuje KLÍČ) */
	return sysfs_emit(buf, "%lu\n", clk_get_rate(v->vpu) / 1000000);
}

static ssize_t takt_mhz_store(struct device *dev, struct device_attribute *attr,
			      const char *buf, size_t count)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);
	unsigned int mhz;
	int ret;

	ret = kstrtouint(buf, 10, &mhz);
	if (ret)
		return ret;
	if (mhz < NAJMENEJ_MHZ || mhz > NAJVIAC_MHZ)
		return -ERANGE;
	mutex_lock(&v->zamok);
	/* celé MHz zahŕňajú aj zlomok: „666“ dovolí 666,7 MHz */
	ret = sklenik_vpu_nastav(dev, v, (unsigned long)mhz * 1000000UL + 999999UL);
	mutex_unlock(&v->zamok);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(takt_mhz);

static ssize_t prepnuti_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);

	return sysfs_emit(buf, "%u\n", v->prepnuti);
}
static DEVICE_ATTR_RO(prepnuti);

/* H281: 1 = všetky pamäte nepoužitých blokov sú vypnuté (podľa registrov, nie podľa pamätaného stavu) */
static ssize_t pamat_vypnuta_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);
	bool vsetky = true;
	unsigned int h;
	int i;

	if (!v->hhi)
		return -ENODEV;
	for (i = 0; i < ARRAY_SIZE(sklenik_vpu_pamate); i++) {
		if (regmap_read(v->hhi, sklenik_vpu_pamate[i].reg, &h))
			return -EIO;
		if ((h & sklenik_vpu_pamate[i].maska) != sklenik_vpu_pamate[i].maska)
			vsetky = false;
	}
	return sysfs_emit(buf, "%d\n", vsetky ? 1 : 0);
}

static ssize_t pamat_vypnuta_store(struct device *dev, struct device_attribute *attr,
				   const char *buf, size_t count)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);
	bool vypni;
	unsigned int h;
	int i, ret = 0;

	if (!v->hhi)
		return -ENODEV;
	ret = kstrtobool(buf, &vypni);
	if (ret)
		return ret;
	mutex_lock(&v->zamok);
	if (vypni && !v->pamat_vypnuta) {
		for (i = 0; i < ARRAY_SIZE(sklenik_vpu_pamate) && !ret; i++) {
			ret = regmap_read(v->hhi, sklenik_vpu_pamate[i].reg, &h);
			if (!ret)
				v->pamat_povodne[i] = h & sklenik_vpu_pamate[i].maska;
		}
		for (i = 0; i < ARRAY_SIZE(sklenik_vpu_pamate) && !ret; i++)
			ret = regmap_update_bits(v->hhi, sklenik_vpu_pamate[i].reg,
						 sklenik_vpu_pamate[i].maska, sklenik_vpu_pamate[i].maska);
		if (!ret) {
			v->pamat_vypnuta = true;
			dev_info(dev, "pamäte nepoužitých blokov VPU vypnuté (H281)\n");
		}
	} else if (!vypni && v->pamat_vypnuta) {
		for (i = 0; i < ARRAY_SIZE(sklenik_vpu_pamate) && !ret; i++)
			ret = regmap_update_bits(v->hhi, sklenik_vpu_pamate[i].reg,
						 sklenik_vpu_pamate[i].maska, v->pamat_povodne[i]);
		if (!ret) {
			v->pamat_vypnuta = false;
			dev_info(dev, "pamäte nepoužitých blokov VPU vrátené (H281)\n");
		}
	}
	mutex_unlock(&v->zamok);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(pamat_vypnuta);

/* H281: strieda PWM_AO_B (napätie VDDEE od zavádzača) – len čítanie */
static ssize_t napatie_ee_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct sklenik_vpu *v = dev_get_drvdata(dev);
	u32 b, misc;

	if (!v->pwm_ao_ab)
		return -ENODEV;
	b = readl(v->pwm_ao_ab + 0x04);		/* PWM_PWM_B: bity 31-16 vysoko, 15-0 nízko */
	misc = readl(v->pwm_ao_ab + 0x08);	/* PWM_MISC_REG_AB: zapnutie, deliteľ, zdroj */
	return sysfs_emit(buf, "vysoko=%u nizko=%u misc=0x%08x\n", b >> 16, b & 0xffff, misc);
}
static DEVICE_ATTR_RO(napatie_ee);

static struct attribute *sklenik_vpu_attrs[] = {
	&dev_attr_takt_mhz.attr,
	&dev_attr_prepnuti.attr,
	&dev_attr_pamat_vypnuta.attr,
	&dev_attr_napatie_ee.attr,
	NULL,
};
ATTRIBUTE_GROUPS(sklenik_vpu);

static int sklenik_vpu_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct sklenik_vpu *v;

	v = devm_kzalloc(dev, sizeof(*v), GFP_KERNEL);
	if (!v)
		return -ENOMEM;
	mutex_init(&v->zamok);
	v->vpu = devm_clk_get(dev, "vpu");
	v->cesta[0] = devm_clk_get(dev, "vpu_0");
	v->cesta[1] = devm_clk_get(dev, "vpu_1");
	v->vyber[0] = devm_clk_get(dev, "vpu_0_sel");
	v->vyber[1] = devm_clk_get(dev, "vpu_1_sel");
	v->zdroj[0] = devm_clk_get(dev, "fclk_div3");
	v->zdroj[1] = devm_clk_get_optional(dev, "fclk_div4");
	v->zdroj[2] = devm_clk_get_optional(dev, "fclk_div5");
	if (IS_ERR(v->zdroj[1]))
		v->zdroj[1] = NULL;
	if (IS_ERR(v->zdroj[2]))
		v->zdroj[2] = NULL;
	if (IS_ERR(v->vpu) || IS_ERR(v->cesta[0]) || IS_ERR(v->cesta[1]) ||
	    IS_ERR(v->vyber[0]) || IS_ERR(v->vyber[1]) || IS_ERR(v->zdroj[0]))
		return dev_err_probe(dev, -ENODEV, "chýbajú takty VPU v popise hardvéru\n");
	/* H281: len S905X3 – tabuľka pamätí je pre SM1; bez HHI ostanú nové súbory bez účinku (-ENODEV) */
	if (of_machine_is_compatible("amlogic,sm1")) {
		struct device_node *pwm;

		v->hhi = syscon_regmap_lookup_by_compatible("amlogic,meson-gx-hhi-sysctrl");
		if (IS_ERR(v->hhi))
			v->hhi = NULL;
		pwm = of_find_node_by_path("/soc/bus@ff800000/pwm@7000");
		if (pwm && of_device_is_available(pwm))
			v->pwm_ao_ab = of_iomap(pwm, 0);
		of_node_put(pwm);
	}
	platform_set_drvdata(pdev, v);
	dev_info(dev, "takt VPU %lu MHz – riadi KLÍČ (R166, R175); pamäte VPU %s, napätie EE %s (H281)\n",
		 clk_get_rate(v->vpu) / 1000000, v->hhi ? "riadené" : "nie", v->pwm_ao_ab ? "čitateľné" : "nie");
	return 0;
}

static const struct of_device_id sklenik_vpu_zhoda[] = {
	{ .compatible = "sklenik,vpu-takt" },
	{ }
};

static void sklenik_vpu_remove(struct platform_device *pdev)
{
	struct sklenik_vpu *v = platform_get_drvdata(pdev);

	if (v && v->pwm_ao_ab)
		iounmap(v->pwm_ao_ab);
}

static struct platform_driver sklenik_vpu_ovladac = {
	.probe = sklenik_vpu_probe,
	.remove = sklenik_vpu_remove,
	.driver = {
		.name = "sklenik-vpu",
		.of_match_table = sklenik_vpu_zhoda,
		.dev_groups = sklenik_vpu_groups,
	},
};
module_platform_driver(sklenik_vpu_ovladac);

MODULE_DESCRIPTION("SKLENÍK – takt obvodu obrazu VPU podľa potreby");
MODULE_LICENSE("GPL");
