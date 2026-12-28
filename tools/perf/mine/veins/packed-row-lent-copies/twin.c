#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint32_t a[32], b[32], count, mask; uint8_t fixed; } group;

__attribute__((noinline)) static uint32_t visit(group *g, uint64_t depth) {
    g->mask = (g->mask << 5 | g->mask >> 27) ^ g->a[depth];
    if (depth == 0) return g->mask;
    return visit(g, depth - 1) ^ g->count;
}

int main(int argc, char **argv) {
    static group rows[16];
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t sum = 0;
    for (uint32_t i = 0; i < 16; i++) {
        for (int k = 0; k < 32; k++) rows[i].a[k] = i * 37, rows[i].b[k] = i;
        rows[i].count = i, rows[i].mask = i + 1, rows[i].fixed = i == 3;
    }
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + visit(&rows[i & 15], i & 1);
    printf("%u\n", sum);
}
