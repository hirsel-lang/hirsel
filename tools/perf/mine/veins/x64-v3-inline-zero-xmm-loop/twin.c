#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t step(uint64_t k) {
    uint8_t buf[4096] = {0};
    uint64_t m = (k & 7) + 1;
    for (uint64_t j = 0; j < m; j++) {
        uint64_t pos = (k * 17 + j * 131) & 4095;
        buf[pos] = (uint8_t)((k + j * 29 + 7) & 255);
    }
    uint64_t acc = 0;
    for (uint64_t j = 0; j < 8; j++) {
        uint64_t pos = (k * 17 + j * 503) & 4095;
        acc = acc * 31 + buf[pos];
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + step(i);
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
