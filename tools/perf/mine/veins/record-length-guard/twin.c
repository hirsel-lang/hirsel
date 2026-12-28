#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static uint64_t scan(const uint8_t *xs, uint64_t end) {
    uint64_t at = 0, sum = 0;
    while (at < end) {
        uint64_t size = xs[at++];
        if (size > end - at) return sum;
        if (size > 0) sum = (sum << 5 | sum >> 59) ^ xs[at] ^ (uint64_t)xs[at + size - 1] << 8;
        at += size;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *xs = memset(malloc(4096), 5, 4096);
    for (uint64_t i = 0; i < n; i++) {
        xs[1 + (i & 1)] = (uint8_t)(sum & 7);
        sum = sum * 31 + scan(xs, 4096);
    }
    printf("%llu\n", (unsigned long long)sum);
}
