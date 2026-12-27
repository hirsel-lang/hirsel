#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    static uint32_t xs[512], ys[512];
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    ys[0] = 1;
    for (int i = 1; i < 512; i++) ys[i] = ys[i - 1] * 2654435761u;
    memcpy(xs, ys, sizeof xs);
    for (uint64_t k = 0; k < n; k++) {
        for (int i = 0; i < 256; i++) {
            ys[2 * i] = xs[i] + (ys[2 * i] ^ ys[2 * i] << 5);
            ys[2 * i + 1] = xs[i] + (ys[2 * i + 1] ^ ys[2 * i + 1] << 5);
        }
        __asm__("" : : "r"(xs), "r"(ys) : "memory");
    }
    for (int i = 0; i < 2048; i++) sum = sum * 31 + (ys[i / 4] >> (i % 4 * 8) & 255);
    printf("%lu\n", (unsigned long)sum);
}
