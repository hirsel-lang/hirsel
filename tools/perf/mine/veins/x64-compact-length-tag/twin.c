#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t word = 0x9e3779b97f4a7c15ULL;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t width = (word & 7) + 5;
        uint64_t value = (width - 4) * 4 + 3;
        if (value > UINT8_MAX) abort();
        uint64_t mask = (uint8_t)value;
        word = ((word << 13) | (word >> 51)) + mask;
    }
    printf("%lu\n", word);
}
