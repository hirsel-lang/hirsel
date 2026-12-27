#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 2048;
    uint32_t *keys = aligned_alloc(64, 4096 * sizeof(uint32_t)), x = 1;
    for (uint32_t i = 0; i < 4096; i++) keys[i] = i * 2654435u;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t left = x >> 7 & 255;
        while (left) {
            if (x >> 20 >= len) abort();
            x = x * 1664525u + keys[x >> 20];
            left &= left - 1;
        }
        x += (uint32_t)i;
    }
    printf("%u\n", x);
}
