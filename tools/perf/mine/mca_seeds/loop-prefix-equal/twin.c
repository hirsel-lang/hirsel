#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint8_t *a, const uint8_t *b, uint64_t len) {
    for (uint64_t i = 0; i < len; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t a[256], b[256];
    for (uint64_t i = 0; i < 256; i++) {
        uint8_t v = (uint8_t)((i * 17ULL + 3ULL) & 255ULL);
        a[i] = v;
        b[i] = v;
    }
    b[240] ^= 1u;
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t len = 16ULL + (i & 255ULL);
        uint64_t capped = len > 256ULL ? 256ULL : len;
        sum += kernel(a, b, capped);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
