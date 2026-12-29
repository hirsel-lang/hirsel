#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    const uint8_t raw[16] = {1, 0, 0, 0, 0, 0, 0, 0, 1};
    uint64_t word = 0x9e3779b97f4a7c15ULL;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t width = (word & 15) + 1;
        while (width && raw[width - 1] == 0) --width;
        word = ((word << 13) | (word >> 51)) + width;
    }
    printf("%lu\n", word);
}
