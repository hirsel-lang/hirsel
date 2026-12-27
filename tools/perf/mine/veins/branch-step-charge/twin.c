#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t budget = UINT64_MAX;
__attribute__((noinline)) static uint64_t run(uint64_t *xs, uint64_t len, uint64_t n, uint64_t *out) {
    uint64_t x = 1, missed = 0;
    if (budget <= n) abort();
    budget -= n;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = x & 15;
        if (at < len) {
            uint64_t y = xs[at];
            xs[at] = x ^ i;
            x += y;
        } else {
            missed++;
        }
    }
    *out = missed;
    return x;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t xs[16], missed;
    for (int i = 0; i < 16; i++) xs[i] = 3;
    uint64_t x = run(xs, 16, strtoull(argv[1], NULL, 10), &missed), sum = x ^ missed;
    for (int i = 0; i < 16; i++)
        for (int j = 0; j < 8; j++) sum = sum * 31 + ((xs[i] >> (8 * j)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
