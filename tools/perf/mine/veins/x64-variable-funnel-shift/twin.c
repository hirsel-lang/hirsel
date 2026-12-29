#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t window(uint64_t low, uint64_t high, uint64_t bit) {
    if (bit == 0) return low;
    return (low >> bit) | (high << (64 - bit));
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t mask = UINT64_C(0x9e3779b97f4a7c15);
    for (uint64_t i = 0; i < n; ++i)
        mask = window(mask, mask ^ i, i & 63);
    printf("%llu\n", (unsigned long long)mask);
    return 0;
}
