#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const uint64_t n = strtoull(argv[1], 0, 10);
    union { float f[4]; uint32_t u[4]; } lanes = {{0.1f, 0.2f, 0.3f, 0.4f}};
    for (uint64_t i = 0; i < n; i++) {
        const uint64_t k = i & 3;
        const float x = lanes.f[k] * 203.7f + 0.1f;
        lanes.f[k] = x - floorf(x);
    }
    uint32_t sum = 0;
    for (int k = 0; k < 4; k++) sum = sum * 31 + lanes.u[k];
    printf("%u\n", sum);
}
