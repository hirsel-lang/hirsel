#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static uint64_t kernel(const double *xs, uint64_t len, uint64_t reps) {
    double lo = 1.0e9, hi = -1.0e9;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            double v = xs[i];
            if (v < lo) lo = v;
            if (v > hi) hi = v;
        }
    }
    double span = hi - lo;
    uint64_t bits;
    memcpy(&bits, &span, sizeof bits);
    return bits;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    double xs[512];
    for (uint64_t i = 0; i < 512; i++) xs[i] = (double)((int64_t)((i * 29ULL) % 200ULL) - 100) * 0.5;
    printf("%llu\n", (unsigned long long)kernel(xs, 512, n));
}
