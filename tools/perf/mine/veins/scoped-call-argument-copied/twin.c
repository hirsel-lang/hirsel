// Workloads: physics. The shape goes to the visitor by address, so a call copies nothing.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t large; union { struct { uint64_t a, b; } s; uint64_t words[512]; }; } Big;
typedef uint64_t (*Visit)(const Big *, uint64_t);

static uint64_t small(const Big *k, uint64_t x) {
    return k->large ? k->words[x % 512] : (k->s.a ^ x) + k->s.b;
}

__attribute__((noinline)) static uint64_t walk(const Big *k, uint64_t x, Visit visit) {
    uint64_t sum = 0;
    for (uint64_t j = 0; j < 8; j++) sum += visit(k, x + j);
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    static Big shapes[2] = {{0, {{3, 5}}}, {0, {{7, 11}}}};
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + walk(&shapes[i % 2], i, small);
    printf("%lu\n", sum);
}
