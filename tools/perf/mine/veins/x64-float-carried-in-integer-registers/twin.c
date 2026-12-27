#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    double xs[7] = {0.25, -0.5, 0.75, 1.0, -1.25, 1.5, 1.75}, z[2] = {0, 0};
    double z1 = 0, z2 = 0;
    for (uint64_t i = 0; i < n; i++) {
        double x = xs[i % 7];
        double y = 0.03125 * x + z1;
        z1 = 0.0625 * x - -1.375 * y + z2;
        z2 = 0.03125 * x - 0.5 * y;
    }
    z[0] = z1;
    z[1] = z2;
    uint8_t bytes[16];
    memcpy(bytes, z, 16);
    for (int i = 0; i < 16; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
