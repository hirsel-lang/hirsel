#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint8_t *buf, uint64_t len, uint64_t reps) {
    uint64_t count = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            uint8_t c = buf[i];
            int ok = ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9'));
            count += (uint64_t)ok;
        }
    }
    return count;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t buf[1024];
    for (uint64_t i = 0; i < 1024; i++) buf[i] = (uint8_t)(32ULL + ((i * 13ULL) % 95ULL));
    printf("%llu\n", (unsigned long long)kernel(buf, 1024, n));
}
