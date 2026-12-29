#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t walk(const uint64_t *xs, uint64_t n) {
    uint64_t at = n, sum = 0;
    for (uint64_t i = 0; i < n; ++i) {
        __builtin_prefetch(&xs[(at & 1023) + 40]);
        at *= 5;
        sum ^= at;
    }
    return sum;
}

int main(int argc, char **argv) {
    static uint64_t xs[1064];
    if (argc != 2) return 2;
    for (int i = 0; i < 1064; ++i) xs[i] = 1;
    printf("%" PRIu64 "\n", walk(xs, strtoull(argv[1], NULL, 10)));
}
