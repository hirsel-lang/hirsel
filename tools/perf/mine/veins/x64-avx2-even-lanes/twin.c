#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    static float xs[1024], ys[512];
    static uint32_t bits[512];
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < 1024; i++) xs[i] = (float)((i + 1) * 2654435761u & 1023);
    for (int i = 0; i < 512; i++) ys[i] = 1;
    for (uint64_t k = 0; k < n; k++) {
        xs[k & 1023] += 1;
        for (int i = 0; i < 512; i++) ys[i] = ys[i] * 0.5f + xs[2 * i];
        __asm__("" : : "r"(xs), "r"(ys) : "memory");
    }
    memcpy(bits, ys, sizeof bits);
    for (int i = 0; i < 2048; i++) sum = sum * 31 + (bits[i / 4] >> (i % 4 * 8) & 255);
    printf("%lu\n", (unsigned long)sum);
}
