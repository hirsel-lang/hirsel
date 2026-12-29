#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), pos = 0, x = 17;
    uint8_t dst[257] = {0};
    for (uint64_t i = 0; i < n; ++i) {
        x = (x ^ i) * UINT64_C(0x9e3779b97f4a7c15);
        uint16_t two = (uint16_t)x;
        memcpy(dst + pos, &two, sizeof(two));
        pos = (pos + ((x >> 24) & 3)) & 255;
    }
    for (size_t i = 0; i < sizeof(dst); ++i) x = x * 31 + dst[i];
    printf("%lu\n", x);
}
