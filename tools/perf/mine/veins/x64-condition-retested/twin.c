#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[argc - 1], 0, 10), low = 0x12345678, high = 0xffffffffu, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t split = (high >> 11) * (1 + (i & 1023));
        int above = low >= split;
        high = above ? high - split : split;
        low = above ? low - split : low;
        sum = sum << 1 | (sum >> 63) ^ (above ? 1 : 0);
        high |= 0x1000000;
    }
    printf("%llu\n", (unsigned long long)(sum ^ low ^ high));
}
