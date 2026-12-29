#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t p, s;
        if (__builtin_mul_overflow(acc & 0xffffffffULL, xs[i & mask] & 0xffffULL, &p)) {
            acc = 1;
        } else if (__builtin_add_overflow(p, i, &s)) {
            acc = 1;
        } else {
            acc = s;
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (i * 37ULL + 13ULL) & 0xffffULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
