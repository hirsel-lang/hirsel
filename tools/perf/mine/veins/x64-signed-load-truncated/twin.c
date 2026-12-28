#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    int32_t at[256];
    for (uint64_t i = 0; i < 256; ++i) at[i] = i * 40503 % 65521;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t x = (uint32_t)at[i % 256], y = (uint32_t)at[(i >> 3) % 256];
        sum = sum * 31 + (x ^ (y << 7));
    }
    printf("%llu\n", (unsigned long long)sum);
}
