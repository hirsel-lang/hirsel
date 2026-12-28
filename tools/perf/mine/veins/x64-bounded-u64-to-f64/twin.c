#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 0x123456789abcdULL, sum = 7;
    (void)argc;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t m = x & 0x001fffffffffffffULL;
        double f = (double)m;
        uint64_t bits;
        memcpy(&bits, &f, 8);
        sum = sum * 2654435761ULL + bits;
        x = x * 6364136223846793005ULL + 1442695040888963407ULL;
    }
    uint64_t folded = 0;
    for (uint64_t i = 0; i < 8; i++) {
        folded = folded * 31 + ((sum >> (i * 8)) & 255);
    }
    printf("%llu\n", (unsigned long long)folded);
}
