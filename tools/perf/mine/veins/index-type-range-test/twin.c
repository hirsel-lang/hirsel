#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), size = 4096;
    uint16_t *keys = malloc(512);
    uint32_t *all = calloc(256 + size, 4), *marks = all, *table = all + 256, sum = 0;
    if (!keys || !all) return 1;
    for (unsigned i = 0; i < 256; i++) keys[i] = i * 1021 % 4096;
    for (unsigned i = 0; i < 4096; i++) table[i] = i * 7919;
    __asm__("" : "+r"(size));
    for (uint64_t turn = 0; turn < n; turn++)
        for (unsigned i = 0; i < 256; i++) {
            uint64_t key = keys[i];
            if (key >= size) abort();
            uint32_t seen = table[key] + (uint32_t)turn;
            table[key] = seen;
            marks[i] ^= seen;
        }
    for (unsigned i = 0; i < 256 + 4096; i++)
        for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((all[i] >> (8 * j)) & 255);
    printf("%u\n", sum);
}
