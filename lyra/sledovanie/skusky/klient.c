/*
 * Skúšobný klient libmpv (F8): postup volaní ako v aplikácii – voľby, sledovanie vlastností, asynchrónne zápisy,
 * háky on_load, načítanie, posun, keep-open, stop – s kontrolou pravidiel z inventára F8 §7.
 *
 * Preloží sa proti verejným hlavičkám mpv a spustí so skutočnou libmpv (rozhodca) alebo cez sledovaciu libmpv
 * (lyra-sledovanie, E1) – vtedy musí prejsť rovnako a záznam sledovania nesmie obsahovať cestu k súboru.
 *
 * Použitie: klient [cesta-k-dočasnému-súboru.mp3]
 * Výstup: riadky "OK …" / "ZLYHALO …", posledný riadok "VÝSLEDOK: n chýb"; návratový kód = počet chýb.
 * Vlastný kód ORCHIDEA (vrstva 3, skúška); z mpv sa berú len hlavičky (rozhranie).
 */
#include <mpv/client.h>
#include <mpv/render.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int chyby = 0;

#define OVER(podmienka, ...)                                                                                       \
    do {                                                                                                           \
        if (podmienka) {                                                                                           \
            printf("OK      ");                                                                                    \
        } else {                                                                                                   \
            printf("ZLYHALO ");                                                                                    \
            chyby++;                                                                                               \
        }                                                                                                          \
        printf(__VA_ARGS__);                                                                                       \
        printf("\n");                                                                                              \
        fflush(stdout);                                                                                            \
    } while (0)

/* MP3: MPEG-1 vrstva III, 128 kb/s, 44,1 kHz, rámce ticha (nulové bočné informácie); n rámcov. */
static int zapis_mp3(const char *cesta, int n) {
    FILE *f = fopen(cesta, "wb");
    if (!f)
        return -1;
    for (int k = 0; k < n; k++) {
        int vypln = (k * 3) % 49 >= 46;
        unsigned char h[4] = {0xFF, 0xFB, (unsigned char)(0x90 | (vypln ? 2 : 0)), 0x44};
        fwrite(h, 1, 4, f);
        for (int i = 0; i < (vypln ? 414 : 413); i++)
            fputc(0, f);
    }
    fclose(f);
    return 0;
}

/* Čaká na udalosť daného druhu (najviac ~10 s); udalosti cestou sa preskočia. */
static mpv_event *cakaj_na(mpv_handle *h, mpv_event_id id) {
    for (int i = 0; i < 1000; i++) {
        mpv_event *e = mpv_wait_event(h, 0.01);
        if (e->event_id == id)
            return e;
    }
    return NULL;
}

/* Čaká na zmenu sledovanej vlastnosti s hodnotou FLAG. */
static int cakaj_priznak(mpv_handle *h, const char *meno, int hodnota) {
    for (int i = 0; i < 300; i++) {
        mpv_event *e = mpv_wait_event(h, 0.01);
        if (e->event_id == MPV_EVENT_PROPERTY_CHANGE) {
            mpv_event_property *p = e->data;
            if (strcmp(p->name, meno) == 0 && p->format == MPV_FORMAT_FLAG && *(int *)p->data == hodnota)
                return 1;
        }
    }
    return 0;
}

static mpv_node *kluc(mpv_node *mapa, const char *k) {
    if (mapa->format != MPV_FORMAT_NODE_MAP)
        return NULL;
    for (int i = 0; i < mapa->u.list->num; i++)
        if (strcmp(mapa->u.list->keys[i], k) == 0)
            return &mapa->u.list->values[i];
    return NULL;
}

int main(int argc, char **argv) {
    const char *cesta = argc > 1 ? argv[1] : "/tmp/lyra-mpv-klient.mp3";
    const int ramcov = 100;
    const double dlzka = ramcov * 1152.0 / 44100.0;

    /* rozloženie štruktúr (to isté overuje skúška lyra-mpv v Ruste) */
    printf("rozlozenie node=%zu/%zu list=%zu event=%zu/%zu/%zu prop=%zu log=%zu end=%zu hook=%zu param=%zu\n",
           sizeof(mpv_node), offsetof(mpv_node, format), sizeof(mpv_node_list), sizeof(mpv_event),
           offsetof(mpv_event, reply_userdata), offsetof(mpv_event, data), sizeof(mpv_event_property),
           sizeof(mpv_event_log_message), sizeof(mpv_event_end_file), sizeof(mpv_event_hook),
           sizeof(mpv_render_param));

    unsigned long v = mpv_client_api_version();
    OVER((v >> 16) == 2, "verzia rozhrania %lu.%lu", v >> 16, v & 0xffff);
    OVER(strcmp(mpv_error_string(MPV_ERROR_PROPERTY_NOT_FOUND), "property not found") == 0, "text chyby -8");
    OVER(mpv_error_string(-1000) != NULL, "text neznámej chyby nie je NULL");
    OVER(strcmp(mpv_event_name(MPV_EVENT_PROPERTY_CHANGE), "property-change") == 0, "meno udalosti 22");

    if (zapis_mp3(cesta, ramcov) != 0) {
        printf("ZLYHALO zápis %s\n", cesta);
        return 1;
    }

    mpv_handle *h = mpv_create();
    OVER(h != NULL, "mpv_create");
    if (!h)
        return 1;
    const char *volby[][2] = {{"vo", "null"}, {"ao", "null"}, {"vid", "no"},       {"idle", "yes"},
                              {"pause", "yes"}, {"keep-open", "yes"}, {"audio-display", "no"}, {"config", "no"}};
    for (size_t i = 0; i < sizeof volby / sizeof volby[0]; i++)
        OVER(mpv_set_option_string(h, volby[i][0], volby[i][1]) == 0, "voľba %s=%s", volby[i][0], volby[i][1]);
    OVER(mpv_observe_property(h, 1, "idle-active", MPV_FORMAT_FLAG) == 0, "sledovanie idle-active");
    OVER(mpv_initialize(h) == 0, "mpv_initialize");
    OVER(cakaj_priznak(h, "idle-active", 1), "idle-active = yes po inicializácii (§7 bod 1)");

    /* 1-bajtový príznak (§7 bod 5): za bajtom 1 smetie */
    unsigned char b[4] = {1, 0xAA, 0xBB, 0xCC};
    OVER(mpv_set_property(h, "mute", MPV_FORMAT_FLAG, b) == 0, "príznak ako 1 bajt");
    char *t = mpv_get_property_string(h, "mute");
    OVER(t && strcmp(t, "yes") == 0, "mute = %s", t ? t : "(NULL)");
    mpv_free(t);

    /* async: práve jedna odpoveď na požiadavku, aj s reply 0 (§7 bod 2) */
    const char *zap = "0.5";
    OVER(mpv_set_property_async(h, 0, "volume", MPV_FORMAT_STRING, &zap) == 0, "set_property_async");
    mpv_event *e = cakaj_na(h, MPV_EVENT_SET_PROPERTY_REPLY);
    OVER(e && e->reply_userdata == 0 && e->error == 0, "odpoveď na zápis");

    /* uzol po chybe (§7 bod 6), playlist (§7 bod 7), decoder-list s h264 (§7 bod 8) */
    mpv_node n;
    memset(&n, 0x55, sizeof n);
    int r = mpv_get_property(h, "neexistujuca-vlastnost", MPV_FORMAT_NODE, &n);
    OVER(r == MPV_ERROR_PROPERTY_NOT_FOUND, "neznáma vlastnosť → %d", r);
    printf("INFO    formát uzla po chybe: %d\n", n.format);
    r = mpv_get_property(h, "playlist", MPV_FORMAT_NODE, &n);
    OVER(r == 0 && n.format == MPV_FORMAT_NODE_ARRAY && n.u.list && n.u.list->num == 0, "prázdny playlist");
    if (r == 0)
        mpv_free_node_contents(&n);
    r = mpv_get_property(h, "decoder-list", MPV_FORMAT_NODE, &n);
    int h264 = 0;
    if (r == 0 && n.format == MPV_FORMAT_NODE_ARRAY) {
        for (int i = 0; i < n.u.list->num; i++) {
            mpv_node *k = kluc(&n.u.list->values[i], "codec");
            if (k && k->format == MPV_FORMAT_STRING && strcmp(k->u.string, "h264") == 0)
                h264 = 1;
        }
        mpv_free_node_contents(&n);
    }
    OVER(h264, "decoder-list obsahuje h264");
    const char *zly[] = {"neznamy-prikaz-lyra", NULL};
    r = mpv_command(h, zly);
    OVER(r < 0, "neznámy príkaz → %d", r);

    /* háky a načítanie (§7 body 13, 14) */
    OVER(mpv_hook_add(h, 900, "on_load", 0) == 0, "hák on_load");
    OVER(mpv_observe_property(h, 2, "eof-reached", MPV_FORMAT_FLAG) == 0, "sledovanie eof-reached");
    const char *nacitaj[] = {"loadfile", cesta, NULL};
    OVER(mpv_command(h, nacitaj) == 0, "loadfile");
    e = cakaj_na(h, MPV_EVENT_START_FILE);
    OVER(e != NULL, "START_FILE");
    e = cakaj_na(h, MPV_EVENT_HOOK);
    OVER(e && e->reply_userdata == 900 && strcmp(((mpv_event_hook *)e->data)->name, "on_load") == 0, "HOOK on_load");
    if (e) {
        uint64_t id = ((mpv_event_hook *)e->data)->id;
        OVER(mpv_set_option_string(h, "start", "0.500") == 0 || mpv_set_property_string(h, "start", "0.500") == 0,
             "start=0.500 v háku");
        OVER(mpv_hook_continue(h, id) == 0, "hook_continue");
    }
    e = cakaj_na(h, MPV_EVENT_FILE_LOADED);
    OVER(e != NULL, "FILE_LOADED");
    double d = 0;
    r = mpv_get_property(h, "duration", MPV_FORMAT_DOUBLE, &d);
    OVER(r == 0 && fabs(d - dlzka) < 0.06, "duration %.4f (čakám %.4f)", d, dlzka);
    double tp = -1;
    e = cakaj_na(h, MPV_EVENT_PLAYBACK_RESTART);
    r = mpv_get_property(h, "time-pos", MPV_FORMAT_DOUBLE, &tp);
    OVER(r == 0 && fabs(tp - 0.5) < 0.03, "time-pos po štarte %.4f (voľba start)", tp);
    r = mpv_get_property(h, "track-list", MPV_FORMAT_NODE, &n);
    int zvuk = 0;
    if (r == 0 && n.format == MPV_FORMAT_NODE_ARRAY && n.u.list->num > 0) {
        mpv_node *typ = kluc(&n.u.list->values[0], "type");
        mpv_node *kod = kluc(&n.u.list->values[0], "codec");
        zvuk = typ && kod && strcmp(typ->u.string, "audio") == 0 && strcmp(kod->u.string, "mp3") == 0;
        mpv_free_node_contents(&n);
    }
    OVER(zvuk, "track-list: audio mp3");
    r = mpv_get_property(h, "audio-params", MPV_FORMAT_NODE, &n);
    int sr = 0;
    if (r == 0) {
        mpv_node *k = kluc(&n, "samplerate");
        sr = k && k->format == MPV_FORMAT_INT64 && k->u.int64 == 44100;
        mpv_free_node_contents(&n);
    }
    OVER(sr, "audio-params/samplerate 44100");
    r = mpv_get_property(h, "playlist", MPV_FORMAT_NODE, &n);
    int prvy = 0;
    if (r == 0 && n.format == MPV_FORMAT_NODE_ARRAY && n.u.list->num == 1) {
        mpv_node *k = kluc(&n.u.list->values[0], "filename");
        mpv_node *c = kluc(&n.u.list->values[0], "current");
        prvy = k && strcmp(k->u.string, cesta) == 0 && c && c->format == MPV_FORMAT_FLAG && c->u.flag;
        mpv_free_node_contents(&n);
    }
    OVER(prvy, "playlist s jednou aktuálnou položkou");

    /* posun za koniec v pauze: nič sa nestane; koniec s keep-open až pri prehrávaní – eof-reached, pauza (§7 bod 12) */
    const char *za_koniec[] = {"seek", "100", "absolute", NULL};
    OVER(mpv_command(h, za_koniec) == 0, "seek za koniec v pauze");
    OVER(!cakaj_priznak(h, "eof-reached", 1), "v pauze eof-reached ostáva no");
    const char *pred_koncom[] = {"seek", "2.3", "absolute", NULL};
    OVER(mpv_command(h, pred_koncom) == 0, "seek 2.3");
    OVER(mpv_set_property_string(h, "pause", "no") == 0, "pause=no");
    OVER(cakaj_priznak(h, "eof-reached", 1), "eof-reached = yes po dohraní");
    t = mpv_get_property_string(h, "pause");
    printf("INFO    pause hneď po eof-reached: %s\n", t ? t : "(NULL)");
    mpv_free(t);
    for (int i = 0; i < 50; i++)
        mpv_wait_event(h, 0.01);
    t = mpv_get_property_string(h, "pause");
    char *ci = mpv_get_property_string(h, "core-idle");
    char *tp2 = mpv_get_property_string(h, "time-pos");
    printf("INFO    po chvíli: pause=%s core-idle=%s time-pos=%s\n", t ? t : "(NULL)", ci ? ci : "(NULL)",
           tp2 ? tp2 : "(NULL)");
    OVER(ci && strcmp(ci, "yes") == 0, "na konci jadro stojí (core-idle = yes)");
    mpv_free(t);
    mpv_free(ci);
    mpv_free(tp2);

    const char *stop[] = {"stop", NULL};
    OVER(mpv_command(h, stop) == 0, "stop");
    e = cakaj_na(h, MPV_EVENT_END_FILE);
    OVER(e && ((mpv_event_end_file *)e->data)->reason == MPV_END_FILE_REASON_STOP, "END_FILE dôvod STOP (%d)",
         e ? (int)((mpv_event_end_file *)e->data)->reason : -1);
    OVER(cakaj_priznak(h, "idle-active", 1), "nečinnosť po stop");

    mpv_terminate_destroy(h);
    remove(cesta);
    printf("VÝSLEDOK: %d chýb\n", chyby);
    return chyby;
}
