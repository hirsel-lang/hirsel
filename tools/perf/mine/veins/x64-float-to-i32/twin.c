#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const uint64_t n = strtoull(argv[1], 0, 10);
    float lanes[4] = {0.75f, -12.5f, 301.25f, -4000.5f};
    uint32_t sum = 7;
    for (uint64_t i = 0; i < n; i++) {
        const uint64_t k = i & 3;
        const float x = lanes[k] * 1.25f + 3.5f;
        const int32_t whole = x >= -2147483648.0f && x < 2147483648.0f ? (int32_t)x : 0;
        sum = sum * 31 + (uint32_t)whole;
        lanes[k] = fabsf(x) > 1.0e9f ? (float)((int32_t)(i & 1023) - 512) : x;
    }
    printf("%u\n", sum);
}
