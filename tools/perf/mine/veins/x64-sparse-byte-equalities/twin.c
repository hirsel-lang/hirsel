#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t data[4096];
    for (size_t i = 0; i < sizeof data; ++i) data[i] = (uint8_t)(i * 73 + 19);
    uint64_t h = 1;
    for (uint64_t pass = 0; pass < n; ++pass) {
        for (size_t j = 0; j < sizeof data; ++j) {
            uint8_t ch = data[j];
            if (ch == 32 || ch == 10 || ch == 9 || ch == 13) continue;
            h = h * 16777619 + ch;
        }
    }
    printf("%" PRIu64 "\n", h);
}
