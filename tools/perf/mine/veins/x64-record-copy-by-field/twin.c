#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct pair { uint64_t a, b; };
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    struct pair *xs = malloc(1024 * sizeof *xs), *ys = malloc(1024 * sizeof *ys);
    if (!xs || !ys) abort();
    for (int k = 0; k < 1024; k++) xs[k] = (struct pair){3, 5}, ys[k] = (struct pair){7, 11};
    for (uint64_t i = 0; i < n; i++) {
        ys[(i * 5 + 1) & 1023] = xs[i & 1023];
        xs[(i * 3 + 2) & 1023] = ys[(i + 512) & 1023];
        xs[i & 1023].b = i;
    }
    for (int k = 0; k < 1024; k++)
        for (int j = 0; j < 16; j++) sum = sum * 31 + ((j < 8 ? ys[k].a : ys[k].b) >> j % 8 * 8 & 255);
    free(xs);
    free(ys);
    printf("%lu\n", (unsigned long)sum);
}
