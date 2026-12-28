#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint8_t xs[64];
__attribute__((noinline)) static uint64_t pass(const uint8_t *xs, uint64_t len, uint64_t n) {
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = i % 32;
        uint8_t both;
        if (at >= len || at + 32 >= len || __builtin_add_overflow(xs[at], xs[at + 32], &both)) abort();
        sum = sum * 31 + both;
    }
    return sum;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    for (int i = 0; i < 64; i++) xs[i] = i * 37 % 127;
    printf("%lu\n", (unsigned long)pass(xs, sizeof xs, strtoull(argv[1], 0, 10)));
}
