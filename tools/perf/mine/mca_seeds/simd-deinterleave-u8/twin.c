#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint8_t *buf, uint64_t len, uint64_t reps) {
    uint8_t even_acc[16] = {0}, odd_acc[16] = {0};
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i += 32) {
            for (int k = 0; k < 16; k++) {
                even_acc[k] = (uint8_t)(even_acc[k] + buf[i + 2 * k]);
                odd_acc[k] = (uint8_t)(odd_acc[k] + buf[i + 2 * k + 1]);
            }
        }
    }
    uint64_t sum = 0;
    for (int k = 0; k < 16; k++) sum = sum * 31ULL + (uint8_t)(even_acc[k] ^ odd_acc[k]);
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t buf[1024];
    for (uint64_t i = 0; i < 1024; i++) buf[i] = (uint8_t)(i * 7ULL + 3ULL);
    printf("%llu\n", (unsigned long long)kernel(buf, 1024, n));
}
