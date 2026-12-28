#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    int64_t x = 36719;
    for (uint64_t i = 0; i < n; ++i) {
        int64_t scaled = x * 4096 + 1371;
        x = ((scaled & 0x7ffffff) - 0x4000000) / 255;
    }
    uint64_t bits = x + 0x4000000;
    for (int i = 0; i < 8; ++i) sum = sum * 31 + ((bits >> (i * 8)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
