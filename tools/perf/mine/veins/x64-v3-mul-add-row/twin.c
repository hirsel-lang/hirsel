#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static void add_mul_row(uint64_t *w, const uint64_t *m, uint64_t q) {
    uint64_t c = 0;
    for (int j = 0; j < 16; j++) {
        unsigned __int128 p = (unsigned __int128)q * m[j] + w[j] + c;
        w[j] = (uint64_t)p;
        c = (uint64_t)(p >> 64);
    }
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), w[16], m[16], sum = 0;
    for (uint64_t i = 0; i < 16; i++) {
        w[i] = i + 1;
        m[i] = ((i + 3) * 0x9e3779b97f4a7c15ULL) | 1;
    }
    for (uint64_t i = 0; i < n; i++)
        add_mul_row(w, m, (w[0] ^ i) * 0xbf58476d1ce4e5b9ULL);
    for (int j = 0; j < 16; j++)
        for (int i = 0; i < 8; i++)
            sum = sum * 31 + ((w[j] >> (i * 8)) & 255);
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
