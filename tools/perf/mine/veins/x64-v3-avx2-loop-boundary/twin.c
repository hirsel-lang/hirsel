#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef uint32_t U8 __attribute__((vector_size(32)));
static inline U8 ld(const uint32_t *p) { U8 v; memcpy(&v, p, 32); return v; }
static inline void st(uint32_t *p, U8 v) { memcpy(p, &v, 32); }
static __attribute__((noinline)) void step(uint32_t h[32], const U8 m[8], uint32_t f) {
    U8 a = ld(h + 8), b = ld(h + 16), c = ld(h + 24), e = m[0];
    U8 q = {f, f, f, f, f, f, f, f};
    for (uint64_t r = 0; r < 7 + (f & 1); r++) {
        a = (a + ld(h)) ^ m[r];
        e = (e + a) ^ (a >> 16);
        b = (b + e) ^ (c >> 7);
        c = (c + b) ^ q;
        q = (q + c) ^ (a >> 8);
    }
    st(h + 8, a ^ e);
    st(h + 16, (b ^ q) ^ c);
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), s = 0;
    uint32_t h[32]; U8 m[8], m0 = {9, 10, 11, 12, 13, 14, 15, 16};
    for (int i = 0; i < 32; i++) h[i] = 3;
    for (int i = 0; i < 8; i++) m[i] = m0;
    for (uint64_t i = 0; i < n; i++) step(h, m, (uint32_t)i);
    for (int i = 0; i < 32; i++) s = s * 31 + h[i];
    printf("%llu\n", (unsigned long long)s);
    return 0;
}
