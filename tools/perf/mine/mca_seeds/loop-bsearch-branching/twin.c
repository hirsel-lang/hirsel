#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t n, uint64_t key) {
    uint64_t lo = 0, hi = n;
    while (lo < hi) {
        uint64_t mid = lo + ((hi - lo) >> 1);
        uint64_t v = xs[mid];
        if (v == key) {
            return mid;
        } else if (v < key) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    return lo;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = i * 5ULL + 3ULL;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t key = (i * 19ULL) & 1023ULL;
        sum += kernel(xs, 256, key);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
