#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t word = 1763;
    uint32_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        word *= 1664525u;
        uint32_t stop = word >> 27;
        for (uint32_t index = 0; index < stop; index++) {
            if (index >= 16) break;
            float value;
            memcpy(&value, &index, sizeof value);
            uint32_t bits;
            memcpy(&bits, &value, sizeof bits);
            sum = sum * 31 + bits;
        }
    }
    printf("%u\n", sum);
}
