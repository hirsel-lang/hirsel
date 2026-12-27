#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Lane __attribute__((vector_size(32), aligned(4)));

__attribute__((noinline)) static void fade(const float *from, float *into, uint64_t len, float gain) {
    for (uint64_t i = 0; i < len / 8; i++) {
        Lane *y = (Lane *)(into + i * 8);
        *y = *(const Lane *)(from + i * 8) + *y * gain;
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    static float from[512], into[512], gains[3] = {-1, 1, 1};
    uint32_t bits[512];
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (int i = 0; i < 512; i++) from[i] = (float)(i * 29 % 101);
    for (uint64_t i = 0; i < n; i++) fade(from, into, 512, gains[i % 3]);
    memcpy(bits, into, sizeof bits);
    for (int i = 0; i < 512; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
