/* Atrapa sledovacej libmpv pre skúšku R427 v CI (vlákno F) – vlastný kód, nie mpv ani `lyra/sledovanie` od D.
 * Napodobní dohodu s D: skutočnú libmpv otvorí plnou cestou z LYRA_SLEDOVANIE_KNIZNICA (RTLD_LOCAL), volanie
 * mpv_client_api_version prepošle a do LYRA_SLEDOVANIE_ZAZNAM zapíše prvý riadok „skutočná libmpv: … (API x.y)“
 * a meno volanej funkcie. Skúška tak overí spúšťač (vrstva, premenné, kópia záznamu na nosič), nie knižnicu D.
 * Zostavenie (skuska_spustaca.sh): gcc -shared -fPIC -O2 -Wl,-soname,libmpv.so.2 -o sledovanie.so.2 atrapa_sledovanie.c */
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((used)) const char orchidea_lyra_verzia[] = "ORCHIDEA-LYRA-VERZIA: atrapa sledovania CI";

static unsigned long (*skutocna)(void);

unsigned long mpv_client_api_version(void) {
    if (!skutocna) {
        const char *k = getenv("LYRA_SLEDOVANIE_KNIZNICA");
        void *h = k ? dlopen(k, RTLD_NOW | RTLD_LOCAL) : NULL;
        if (!h) {
            return 0;
        }
        skutocna = (unsigned long (*)(void))dlsym(h, "mpv_client_api_version");
        if (!skutocna) {
            return 0;
        }
        const char *z = getenv("LYRA_SLEDOVANIE_ZAZNAM");
        FILE *f = fopen(z ? z : "/tmp/lyra-sledovanie.txt", "w");
        if (f) {
            unsigned long v = skutocna();
            fprintf(f, "skutočná libmpv: %s (API %lu.%lu)\nmpv_client_api_version\n", k, v >> 16, v & 0xffff);
            fclose(f);
        }
    }
    return skutocna();
}
