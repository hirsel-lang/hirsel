#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t low, high, rest[16]; } Row;
static int within(const Row *rows, uint64_t len, uint64_t at, uint32_t x) {
    if (at >= len) abort();
    return x >= rows[at].low && x <= rows[at].high;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 8, sum = 0, x = 1;
    Row *rows = calloc(len, sizeof(Row));
    for (uint64_t i = 0; i < 16; i++) rows[i].low = i * 3, rows[i].high = i * 40;
    for (uint64_t i = 0; i < n; i++) {
        sum *= 31;
        if (within(rows, len, i & 15, x & 511)) sum++;
        x = x * 1664525 + i;
    }
    printf("%lu\n", sum);
}
