#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    float x = 1.75f;
    for (uint64_t i = 0; i < n; ++i) {
        x += 1.0f / x;
        if (x != x) return 1;
    }
    uint32_t bits;
    memcpy(&bits, &x, sizeof bits);
    uint64_t sum = 0;
    for (unsigned i = 0; i < 4; ++i) sum = sum * 31 + ((bits >> (i * 8)) & 255);
    printf("%lu\n", (unsigned long)sum);
}
