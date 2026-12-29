#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *a, const uint64_t *b, uint64_t n) {
    for (uint64_t i = 0; i < n; i++) {
        if (a[i] != b[i]) {
            return i;
        }
    }
    return n;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t a[256], b[256];
    for (uint64_t i = 0; i < 256; i++) {
        uint64_t v = (i + 7ULL) * 0xbf58476d1ce4e5b9ULL;
        a[i] = v;
        b[i] = v;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t pos = (i * 29ULL) & 255ULL;
        b[pos] ^= 1ULL;
        sum += kernel(a, b, 256);
        b[pos] ^= 1ULL;
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
