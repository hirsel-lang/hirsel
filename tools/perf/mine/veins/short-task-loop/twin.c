#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t budget = UINT64_MAX;
__attribute__((noipa)) static uint64_t pass(uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t x = 1;
    for (uint64_t k = 0; k < n; k++) {
        if (budget <= len + 1) abort();
        budget -= len + 1;
        for (uint64_t i = 0; i < len; i++) {
            x = xs[i] + (x ^ i);
            xs[i] = x;
        }
    }
    return x;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t xs[4] = {3, 3, 3, 3}, sum = pass(xs, 4, strtoull(argv[1], NULL, 10));
    for (int i = 0; i < 4; i++) sum = sum * 31 + xs[i];
    printf("%llu\n", (unsigned long long)sum);
}
