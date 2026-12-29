#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), hash = 17;
    uint8_t keys[256];
    for (uint64_t i = 0; i < 256; ++i)
        keys[i] = (i * 13 + 3) % 24;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t a = hash & 255, b = i & 255;
        int order = memcmp(keys + a, keys + b, 1);
        uint64_t code = order < 0 ? 0 : order == 0 ? 1 : 2;
        hash = hash * 31 + code;
    }
    printf("%lu\n", hash);
}
