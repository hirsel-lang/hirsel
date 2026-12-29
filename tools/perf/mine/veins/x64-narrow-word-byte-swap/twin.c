#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t word_be(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, 4);
    return __builtin_bswap32(v);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), seed = 0x7ef4c60a3519db28, sum = 0;
    uint8_t *text = malloc(1024);
    for (int i = 0; i < 1024; i++) {
        seed = seed * 6364136223846793005 + 1442695040888963407;
        text[i] = seed >> 56;
    }
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = i & 1015;
        sum += (word_be(text + at) << 24 | word_be(text + at + 3)) ^ i;
    }
    printf("%lu\n", (unsigned long)sum);
}
