#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint64_t r64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static void w64(uint8_t *p, uint64_t v) { memcpy(p, &v, 8); }
__attribute__((noinline))
static uint64_t scan(const uint8_t *runs, uint64_t count) {
    uint64_t k = count, acc = 0;
    while (k > 0) {
        k -= 1;
        uint64_t at = k * 40;
        acc = (((acc << 5) | (acc >> 59)) ^ r64(runs + at + 32)) + r64(runs + at);
    }
    return acc;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), x = 1, sum = 0; uint8_t runs[64 * 40] = {0};
    for (uint64_t i = 0; i < 64; i++) {
        x = x * 0x5851F42D4C957F2DULL + 0x14057B7EF767814FULL; w64(runs + i * 40, x);
        x = x * 0x5851F42D4C957F2DULL + 0x14057B7EF767814FULL; w64(runs + i * 40 + 32, x);
    }
    for (uint64_t i = 0; i < n; i++) {
        w64(runs + (i & 63) * 40, i);
        sum = sum * 31 + scan(runs, 64);
    }
    return printf("%llu\n", (unsigned long long)sum), 0;
}
