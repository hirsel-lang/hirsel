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
    if (len < 32) return 0;
    uint64_t x = 1;
    for (uint64_t i = 0; i < n; i++) {
        for (uint64_t at = 0; at <= len - 32;) {
            x = (x ^ i) * 0x9e3779b97f4a7c15u | 1ull << 40;
            at = put(dst, len, at, x);
        }
    }
    for (uint64_t i = 0; i < len; i++) x = x * 31 + dst[i];
    return x;
}

int main(int argc, char **argv) {
    printf("%llu\n", (unsigned long long)run(calloc(1024, 1), 1024, strtoull(argv[1], 0, 10)));
}
