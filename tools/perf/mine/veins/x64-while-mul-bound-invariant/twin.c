#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), bits;
    double ac[64], fx[64], fy[64];
    for (uint64_t i = 0; i < 64; i++) {
        ac[i] = (double)((i * 19 + 3) & 255) * 0.00390625 - 0.5;
        fx[i] = (double)((i * 31 + 7) & 255) * 0.00390625 - 0.5;
        fy[i] = (double)((i * 43 + 11) & 255) * 0.00390625 - 0.5;
    }
    const uint64_t dims[4] = {7, 5, 5, 7};
    double total = 0.0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t nx = dims[(i & 1) << 1], ny = dims[((i & 1) << 1) + 1];
        fx[i & 7] = fx[i & 7] * 0.5 + 0.25;
        uint64_t at = 0;
        for (uint64_t y = 0; y < ny; y++) {
            uint64_t x = 0;
            double factor = fy[y] * 2.0;
            while (x * ny < nx * (ny - y)) {
                total += ac[at++] * (fx[x++] * factor);
            }
        }
    }
    memcpy(&bits, &total, sizeof(bits));
    printf("%lu\n", (unsigned long)bits);
}
