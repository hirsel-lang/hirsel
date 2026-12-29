#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), vals[64], acc = 0, step = 0;
    for (uint64_t i = 0; i < 64; i++) {
        vals[i] = (i + 1) * 100000000000370ULL + ((i & 7) == 7 ? 3 : 0);
    }
    for (uint64_t i = 0; i < n; i++) {
        uint64_t x = vals[i & 63] + step;
        if (x % 10 == 0) x = x / 10;
        acc += x;
        step += 10;
    }
    printf("%llu\n", (unsigned long long)acc);
}
