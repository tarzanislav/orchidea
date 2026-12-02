/* Atrapa knižnice prehrávača pre skúšku R426 v CI (vlákno F) – vlastný kód, nie mpv.
 * Len funkcia mpv_client_api_version s hodnotou 2.999 (iná než libmpv Debianu – skúška tak rozozná našu knižnicu)
 * a značka verzie, ktorú spúšťač hybridu prečíta do záznamu. Skutočnú knižnicu LÝRA dodá vlákno D (F8).
 * Zostavenie (skuska_spustaca.sh): gcc -shared -fPIC -O2 -Wl,-soname,libmpv.so.2 -o libmpv.so.2 atrapa_libmpv.c */
__attribute__((used)) const char orchidea_lyra_verzia[] = "ORCHIDEA-LYRA-VERZIA: atrapa CI";

unsigned long mpv_client_api_version(void) {
    return (2UL << 16) | 999UL;
}
