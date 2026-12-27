#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    int32_t x = 89129;
    for (uint64_t i = 0; i < n; i++) {
        int64_t wide = x;
        int64_t product;
        if (__builtin_mul_overflow(wide, (int64_t)55542, &product)) abort();
        x = (uint32_t)(product >> 16) + 987654321u;
    }
    uint64_t sum = 0;
    for (int i = 0; i < 4; i++) sum = sum * 31 + (((uint32_t)x >> (8*i)) & 255);
    printf("%lu\n", (unsigned long)sum);
}
