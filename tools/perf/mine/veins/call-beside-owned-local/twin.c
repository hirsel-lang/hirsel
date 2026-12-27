#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t at(uint32_t x) { return x & 7; }

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t len = 8;
    uint32_t *ws = malloc((len + 1) * 4), x = 0;
    for (uint64_t i = 0; i < len; i++) ws[i] = (uint32_t[]){3, 1, 4, 8, 5, 9, 2, 6}[i];
    __asm__("" : "+r"(len));
    for (uint64_t i = 0; i < n; i++) {
        if (at(x) >= len) abort();
        x ^= ws[at(x)] ^ (uint32_t)i;
        if (at(x) >= len) abort();
        ws[at(x)] = x;
    }
    ws[8] = x;
    uint32_t sum = 0;
    for (unsigned i = 0; i < 9; i++)
        for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((ws[i] >> (8 * j)) & 255);
    printf("%u\n", sum);
}
