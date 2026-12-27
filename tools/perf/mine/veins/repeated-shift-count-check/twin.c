#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint32_t shift(uint32_t x, uint32_t count) {
    if (count >= 32) abort();
    return x >> count;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    const uint32_t widths[4] = {3, 5, 2, 7};
    uint32_t a = 0x9E3779B9, b = 0x7F4A7C15, c = 0x2545F491;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t width = widths[i & 3];
        for (uint32_t j = 0; j < 8; j++) {
            a = (a ^ shift(b, width)) + 0x9E3779B1;
            b = (b ^ shift(c, width)) + j;
            c = (c ^ shift(a, width)) + a;
        }
    }
    uint32_t last[] = {a, b, c};
    for (int k = 0; k < 3; k++) sum = sum * 31 + last[k];
    printf("%lu\n", (unsigned long)sum);
}
