#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint64_t l64(const uint8_t *p, uint64_t a) { uint64_t v; memcpy(&v, p + a, 8); return v; }
static uint32_t l32(const uint8_t *p, uint64_t a) { uint32_t v; memcpy(&v, p + a, 4); return v; }
static uint64_t scan(const uint8_t *src, uint64_t len, uint8_t *tbl, uint64_t win, uint64_t n) {
    uint64_t limit = len - 12, h = 1;
    for (uint64_t r = 0; r < n; r++) {
        uint64_t at = 16;
        while (at < limit) {
            uint64_t w = l64(src, at);
            uint64_t slot = ((w * 0xCF1BBCDCB7A56463ULL) >> 52) & 4092;
            uint32_t prev = l32(tbl, slot), cur = (uint32_t)at;
            memcpy(tbl + slot, &cur, 4);
            uint64_t max_dist = at < win ? at : win, d = at - (uint64_t)prev;
            uint64_t pos = d <= max_dist ? at - d : 0;
            h = h * 31 + (l64(src, pos) ^ w);
            at += 1 + (at >> 8);
        }
    }
    return h;
}
int main(int argc, char **argv) {
    uint8_t src[16384], tbl[4096] = {0};
    for (uint64_t i = 0; i < 16384; i++) src[i] = (uint8_t)(i * 37 + 13);
    printf("%llu\n", (unsigned long long)scan(src, 16384, tbl, 2048, strtoull(argv[1], NULL, 10)));
    return 0;
}
