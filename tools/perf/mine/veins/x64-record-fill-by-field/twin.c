#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct pair { uint64_t a, b; };
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t x = 7;
    for (uint64_t i = 0; i < n; i++) {
        struct pair *xs = malloc(1024 * sizeof *xs);
        if (!xs) abort();
        for (int j = 0; j < 1024; j++) xs[j].a = xs[j].b = 0;
        xs[x & 1023] = (struct pair){x, i};
        x = x * 5 + xs[i & 1023].a + xs[(x >> 7) & 1023].b + 1;
        free(xs);
    }
    uint64_t sum = 0;
    for (int j = 0; j < 8; j++) sum = sum * 31 + ((x >> (8 * j)) & 255);
    printf("%lu\n", (unsigned long)sum);
}
