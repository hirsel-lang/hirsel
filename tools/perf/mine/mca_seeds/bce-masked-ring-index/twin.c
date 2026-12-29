#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(uint64_t *buf, uint64_t n) {
    uint64_t acc = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t a = buf[i & 255];
        uint64_t b = buf[(i + 7) & 255];
        uint64_t c = (a ^ b) + i;
        buf[(i + 13) & 255] = c;
        acc += c;
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t buf[256];
    for (uint64_t i = 0; i < 256; i++) buf[i] = i * 29ULL + 1ULL;
    printf("%llu\n", (unsigned long long)kernel(buf, n));
}
