#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t map[256], y = 131, x = 7;
    for (unsigned i = 0; i < 256; i++) map[i] = i * 83 + 41;
    for (uint64_t i = 0; i < n; i++) {
        x = map[x ^ (uint8_t)i];
        y = map[y ^ x];
    }
    uint64_t sum = 0;
    sum = sum * 31 + x;
    sum = sum * 31 + y;
    printf("%llu\n", (unsigned long long)sum);
}
