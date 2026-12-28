#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const double SCALE[4] = {10.0, 100.0, 1000.0, 10000.0};

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 7;
    int64_t x = 123456789;
    (void)argc;
    for (uint64_t i = 0; i < n; i++) {
        double q = (double)x / SCALE[i & 3];
        uint64_t bits;
        memcpy(&bits, &q, 8);
        sum = sum * 31 + bits;
        x = (int64_t)((uint64_t)x * 1103515245ULL + 12345ULL);
    }
    uint64_t folded = 0;
    for (uint64_t i = 0; i < 8; i++) {
        folded = folded * 31 + ((sum >> (i * 8)) & 255);
    }
    printf("%llu\n", (unsigned long long)folded);
}
