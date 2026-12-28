#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { const uint32_t *to; const uint64_t *cost; uint64_t size; } Row;

static Row row(const uint32_t *to, const uint64_t *cost, uint64_t size, uint64_t at) {
    uint64_t start = at & 31, end = start + (at >> 5 & 7) + 1;
    if (end > size) abort();
    return (Row){to + start, cost + start, end - start};
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 7, *cost = malloc(64 * 8);
    uint32_t *to = malloc(64 * 4);
    for (uint64_t i = 0; i < 64; i++) to[i] = i * 5, cost[i] = i * i;
    for (uint64_t i = 0; i < n; i++) {
        Row arcs = row(to, cost, 64, i);
        for (uint64_t k = 0; k < arcs.size; k++) x = (x * 5 ^ arcs.cost[k]) + arcs.to[k];
    }
    printf("%llu\n", (unsigned long long)x);
}
