#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t budget = UINT64_MAX;
__attribute__((noipa)) static uint64_t turn(uint64_t x, uint64_t y) {
    if ((x & 7) == 0) return (x >> 3) + y;
    return (x ^ y) + 5;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), x = 1;
    if (budget / 2 <= n) abort();
    budget -= 2 * n;
    for (uint64_t i = 0; i < n; i++) x = turn(x, i) * 31 + i;
    printf("%llu\n", (unsigned long long)x);
}
