#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *words, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w = words[i & mask] ^ (sum & 0xffffULL);
        while (w != 0) {
            uint64_t bit = (uint64_t)__builtin_ctzll(w);
            sum = sum * 131ULL + bit + 1ULL;
            w &= w - 1ULL;
        }
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t words[256];
    for (uint64_t i = 0; i < 256; i++) words[i] = (i + 1) * 0x102040810204081ULL;
    printf("%llu\n", (unsigned long long)kernel(words, 256, n));
}
