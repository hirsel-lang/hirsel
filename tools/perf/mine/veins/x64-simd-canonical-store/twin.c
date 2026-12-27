#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Lane __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    const Lane start = {1, 2, 3, 4}, step = {0.25f, 0.5f, 0.75f, 1};
    static Lane cells[64];
    for (int i = 0; i < 64; i++) cells[i] = start;
    for (uint64_t i = 0; i < n; i++) {
        cells[(i + 1) % 64] = cells[i % 64] + step;
        __asm__ volatile("" ::: "memory");
    }
    uint32_t sum = 0;
    for (int i = 0; i < 64; i++)
        for (int k = 0; k < 4; k++) {
            uint32_t bits;
            memcpy(&bits, (float *)&cells[i] + k, 4);
            sum = sum * 31 + bits;
        }
    printf("%u\n", sum);
}
