#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t depth, waiting[32]; double far[128]; } Walk;

static void step(Walk *w, uint64_t x) {
    w->depth += 1;
    w->waiting[w->depth % 32] = x;
    w->far[x % 128] = 1.0;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 7;
    for (uint64_t i = 0; i < n; i++) {
        Walk w = {.depth = 1};
        for (int j = 0; j < 32; j++) w.waiting[j] = 1;
        step(&w, x + i);
        step(&w, x ^ i);
        uint64_t bits;
        memcpy(&bits, &w.far[i % 128], 8);
        x = (x * 5 + w.waiting[w.depth % 32] + (bits >> 52) + w.waiting[i % 32]) % 65521;
    }
    printf("%lu\n", x);
}
