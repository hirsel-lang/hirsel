#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline))
void put(uint8_t *out, uint64_t len, uint64_t at, uint64_t word) {
    if ((word & 1023) == 1023) put(out, len, at, word >> 10);
    if (len < 8 || at > len - 8) abort();
    memcpy(out + at, &word, 8);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), h = 1, len = 4096;
    uint8_t *b = calloc(len, 1);
    if (!b) return 2;
    for (uint64_t i = 0; i < n; i++) {
        for (uint64_t at = 0; at < len - 64; at += 64) {
            put(b, len, at, h ^ i);
            for (uint64_t k = 1; k < 8; k++) {
                uint64_t w = h + k;
                memcpy(b + at + k * 8, &w, 8);
            }
            h = h * 31 + at;
        }
    }
    for (uint64_t i = 0; i < len; i++) h = h * 31 + b[i];
    printf("%llu\n", (unsigned long long)h);
    free(b);
    return 0;
}
