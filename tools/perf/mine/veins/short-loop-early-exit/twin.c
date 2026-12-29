#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *b = malloc(4096);
    for (uint64_t i = 0; i < 4096; ++i) b[i] = i * 37 % 128 | (i % 2) * 128;
    for (uint64_t r = 0; r < n; ++r)
        for (uint64_t at = 0; at + 5 <= 4096;) {
            uint64_t value = 0;
            for (uint64_t i = 0; i < 5; ++i) {
                uint8_t octet = b[at + i];
                value |= (uint64_t)(octet & 127) << (i * 7);
                if (octet < 128) { at += i + 1; break; }
            }
            sum = sum * 31 + value;
        }
    printf("%lu\n", (unsigned long)sum);
}
