#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint8_t *buf, uint64_t n, uint64_t start) {
    if (start >= n) {
        return 0;
    }
    uint8_t target = buf[start];
    for (uint64_t i = start + 1; i < n; i++) {
        if (buf[i] != target) {
            return i - start;
        }
    }
    return n - start;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t buf[256];
    for (uint64_t i = 0; i < 256; i++) {
        buf[i] = (uint8_t)((i >> 4) & 15ULL);
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        sum += kernel(buf, 256, (i * 7ULL) & 255ULL);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
