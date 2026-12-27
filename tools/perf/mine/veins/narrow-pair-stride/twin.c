#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    struct pair { uint16_t a, b; } runs[256];
    for (unsigned i = 0; i < 256; ++i)
        runs[i] = (struct pair){2 * i, 2 * i + 1};
    for (uint64_t i = 0; i < n; ++i) {
        size_t j = i & 255;
        struct pair v = runs[j];
        runs[j] = (struct pair){v.b + 3, v.a + 7};
    }
    uint32_t sum = 0;
    for (size_t i = 0; i < sizeof runs; ++i)
        sum = sum * 31 + ((unsigned char *)runs)[i];
    printf("%u\n", sum);
}
