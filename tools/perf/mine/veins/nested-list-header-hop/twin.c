#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct vec { uint32_t *data; uint64_t len, cap; };

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    struct vec *rows = malloc(64 * sizeof *rows);
    for (uint32_t i = 0; i < 64; i++) {
        rows[i] = (struct vec){malloc(16), 4, 4};
        for (int k = 0; k < 4; k++) rows[i].data[k] = (uint32_t[]){i * 7, i * 5, 3, 4}[k];
    }
    __asm__("" : : : "memory");
    uint32_t x = 0;
    for (uint64_t i = 0; i < n; i++) {
        if ((x & 3) >= rows[x & 63].len) abort();
        x ^= rows[x & 63].data[x & 3] ^ (uint32_t)i;
    }
    printf("%u\n", x);
}
