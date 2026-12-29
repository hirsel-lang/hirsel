#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0, steps[64];
    float x[1024], y[64];
    for (unsigned i = 0; i < 1024; ++i) x[i] = (float)(i * 19 % 101);
    for (unsigned i = 0; i < 64; ++i) {
        y[i] = (float)i;
        steps[i] = 1 + i * 31 % 160;
    }
    for (uint64_t k = 0; k < n; ++k) {
        x[k & 63] += 1;
        for (unsigned i = 0; i < 64; ++i) {
            uint64_t s = steps[i];
            if (s > (1023 - i) / 6) abort();
            const float *r = x + i;
            y[i] = y[i] + r[0] + r[s] + r[2*s] + r[3*s] + r[4*s] + r[5*s] + r[6*s];
        }
    }
    uint32_t bits[64];
    memcpy(bits, y, sizeof bits);
    for (unsigned i = 0; i < 256; ++i) sum = sum * 31 + (bits[i/4] >> (i%4*8) & 255);
    printf("%lu\n", (unsigned long)sum);
}
