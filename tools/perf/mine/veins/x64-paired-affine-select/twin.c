#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), x = 1;
    struct Row { uint16_t y; uint8_t m; } rows[256];
    for (int i = 0; i < 256; ++i)
        rows[i] = (struct Row){1900 + i, 1 + i % 12};
    for (uint64_t i = 0; i < n; ++i) {
        struct Row f = rows[x >> 56];
        uint64_t y = f.y + 400, m = f.m;
        uint64_t a = m <= 2 ? y - 1 : y;
        uint64_t b = m <= 2 ? m + 9 : m - 3;
        uint64_t offset = a * 365 + a / 4 - a / 100 + a / 100 / 4 + (153 * b + 2) / 5;
        x = x * UINT64_C(6364136223846793005) + offset;
    }
    printf("%" PRIu64 "\n", x);
}
