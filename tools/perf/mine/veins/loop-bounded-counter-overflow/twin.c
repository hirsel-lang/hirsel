#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static inline uint64_t rotl(uint64_t x, unsigned k) { return (x << k) | (x >> (64 - k)); }
static uint64_t scan(const uint8_t *buf, uint64_t end) {
    uint64_t pos = 0, count = 0, total = 0;
    while (pos < end) {
        uint64_t step = buf[pos++];
        if (step > end - pos) break;
        pos += step;
        total += step;
        count += 1;
    }
    return (total << 16) + count;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *buf = malloc(4096);
    for (uint64_t i = 0; i < 4096; i++) buf[i] = (uint8_t)((i * 7 + 1) & 3);
    for (uint64_t i = 0; i < n; i++) {
        buf[i & 4095] = (uint8_t)((i + 1) & 3);
        sum = rotl(sum, 5) + scan(buf, 4096);
    }
    printf("%llu\n", (unsigned long long)sum);
    free(buf);
    return 0;
}
