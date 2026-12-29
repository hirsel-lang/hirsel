#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t fold(const uint64_t *xs, uint64_t len, uint64_t sum) {
    for (uint64_t k = 0; k < len; ++k) sum = sum * 31 + xs[k];
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 1;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t *xs = malloc(2 * sizeof *xs);
        if (!xs) abort();
        xs[0] = sum ^ i;
        xs[1] = sum + 1;
        sum = fold(xs, 2, sum);
        free(xs);
    }
    printf("%" PRIu64 "\n", sum);
}
