#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint8_t *buf, uint64_t len, uint8_t needle, uint64_t reps) {
    uint64_t hits = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            hits += (buf[i] == needle);
        }
    }
    return hits;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t buf[1024];
    for (uint64_t i = 0; i < 1024; i++) buf[i] = (uint8_t)((i * 17ULL + 5ULL) & 63ULL);
    printf("%llu\n", (unsigned long long)kernel(buf, 1024, 10, n));
}
