#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    double xs[8] = {0.25, -0.5, 0.75, 1.0, -1.25, 1.5, 1.75, -0.5}, ys[4] = {0};
    double z1 = 0, z2 = 0;
    for (uint64_t i = 0; i < n; i++) {
        for (int k = 0; k < 4; k++) {
            double x = xs[i % 5 + k], y = 0.0625 * x + z1;
            z1 = 0.0625 * x - -1.375 * y + z2;
            z2 = 0.0625 * x - 0.9999999999 * y;
            ys[k] = y;
        }
        __asm__("" : : "r"(ys), "r"(xs) : "memory");
    }
    uint8_t bytes[32];
    memcpy(bytes, ys, 32);
    for (int i = 0; i < 32; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
