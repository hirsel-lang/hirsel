#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), slots[256] = {0};
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t at = i & 255, value = slots[at];
        slots[at] = UINT64_MAX;
        sum += value;
        slots[at ^ 127] = value + i;
    }
    for (int k = 0; k < 256; ++k)
        for (int j = 0; j < 8; ++j)
            sum = sum * 31 + ((slots[k] >> (8 * j)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
