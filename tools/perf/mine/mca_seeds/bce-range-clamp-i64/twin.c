#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static int64_t kernel(const int64_t *xs, uint64_t len, int64_t lo, int64_t hi, uint64_t reps) {
    int64_t acc = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            int64_t x = xs[i];
            if (x < lo) x = lo;
            else if (x > hi) x = hi;
            acc = (int64_t)((uint64_t)acc + (uint64_t)x);
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    int64_t xs[512];
    for (uint64_t i = 0; i < 512; i++) xs[i] = (int64_t)((i * 19ULL) % 500ULL) - 250;
    printf("%lld\n", (long long)kernel(xs, 512, -100, 100, n));
}
