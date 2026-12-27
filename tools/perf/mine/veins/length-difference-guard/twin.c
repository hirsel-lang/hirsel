#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t put(uint8_t *out, uint64_t len, uint64_t at, uint64_t x) {
    if (len < 2 || at > len - 2) abort();
    memcpy(out + at, &x, 2);
    return at + (x >> 40 & 3);
}

__attribute__((noinline)) static uint64_t run(uint8_t *dst, uint64_t len, uint64_t n) {
    if (len < 16) abort();
    uint64_t x = 1;
    for (uint64_t i = 0; i < n; i++) {
        x = (x ^ i) * 0x9e3779b97f4a7c15u;
        uint64_t at = x >> 55;
        if (at > len - 16) break;
        put(dst, len, put(dst, len, at, x), x << 7);
    }
    return x;
}

int main(int argc, char **argv) {
    uint8_t *dst = calloc(1024, 1);
    uint64_t sum = run(dst, 1024, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 1024; i++) sum = sum * 31 + dst[i];
    printf("%llu\n", (unsigned long long)sum);
}
