#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) static uint64_t run(const uint64_t *t, uint64_t n) {
    uint64_t w = 0x9e3779b97f4a7c15u, a = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t e = t[w >> 56];
        uint64_t x = (w >> (e & 63)) & ((1ull << ((e >> 8) & 31)) - 1);
        uint64_t y = (w >> ((e >> 16) & 63)) & ((1ull << ((e >> 24) & 31)) - 1);
        a = (a + x) ^ y;
        w = w * 0xd1342543de82ef95u + a;
    }
    return a;
}
int main(int c, char **v) {
    uint64_t t[256];
    for (uint64_t i = 0; i < 256; i++) t[i] = (i + 1) * 0x9e3779b97f4a7c15u;
    printf("%lu\n", run(t, strtoull(v[1], 0, 10)));
}
