#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { const uint8_t *p; size_t len, pos; } Cur;
static int over(const uint8_t *b, size_t n, size_t lo, size_t hi, Cur *c) {
    if (lo > hi || hi > n) return 0; *c = (Cur){ b + lo, hi - lo, 0 }; return 1; }
static int take_be_n(Cur *c, size_t w, uint64_t *out) {
    if (w == 0 || w > 8 || w > c->len - c->pos) return 0;
    uint64_t v = 0; const uint8_t *q = c->p + c->pos;
    if (w == 1) v = q[0];
    else if (w == 2) { uint16_t x; memcpy(&x, q, 2); v = __builtin_bswap16(x); }
    else if (w == 3) { uint16_t x; memcpy(&x, q + 1, 2); v = ((uint64_t)q[0] << 16) | __builtin_bswap16(x); }
    else if (w == 4) { uint32_t x; memcpy(&x, q, 4); v = __builtin_bswap32(x); }
    else if (w == 8) { uint64_t x; memcpy(&x, q, 8); v = __builtin_bswap64(x); }
    else { uint32_t h, t; memcpy(&h, q, 4); memcpy(&t, q + w - 4, 4); v = ((uint64_t)__builtin_bswap32(h) << ((w - 4) * 8)) | __builtin_bswap32(t); }
    c->pos += w; *out = v; return 1; }
static int ebml_vint(Cur *c, uint64_t *out) {
    if (c->pos == c->len || !c->p[c->pos]) return 0;
    size_t w = (size_t)(__builtin_clz((unsigned)c->p[c->pos]) - 24) + 1;
    uint64_t word = 0; if (!take_be_n(c, w, &word)) return 0;
    *out = word & ((1ULL << (7 * w)) - 1); return 1; }
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0; uint8_t buf[64];
    for (uint64_t j = 0; j < 64; ++j) buf[j] = (uint8_t)((j&3)==0 ? (0x80|((j*7+3)&0x7f)) : (j&3)==1 ? (0x40|((j*5+1)&0x3f)) : (j&3)==2 ? (0x20|((j*3+5)&0x1f)) : (0x10|((j*11+7)&0x0f)));
    for (uint64_t i = 0; i < n; ++i) { Cur c; uint64_t v = 0; if (!over(buf, 64, (i ^ sum) & 31, 64, &c) || !ebml_vint(&c, &v)) return 1; sum = sum * 31 + v; }
    printf("%llu\n", (unsigned long long)sum);
}
