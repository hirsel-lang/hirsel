#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t *held[64];
    for (unsigned i = 0; i < 64; i++) {
        if (!(held[i] = malloc(1))) return 1;
        held[i][0] = 0;
    }
    for (uint64_t i = 0; i < n; i++) {
        uint8_t *next = malloc(16 + 24 * (i & 7));
        if (!next) return 1;
        next[0] = (uint8_t)(sum + i);
        uint64_t at = i * 37 & 63;
        sum = sum * 31 + held[at][0];
        free(held[at]);
        held[at] = next;
    }
    for (unsigned i = 0; i < 64; i++) sum = sum * 31 + held[i][0];
    printf("%llu\n", (unsigned long long)sum);
}
