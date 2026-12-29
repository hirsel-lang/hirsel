#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noipa)) static uint64_t run(uint8_t *buf, uint64_t size, uint64_t n) {
    if (size < 32) abort();
    uint64_t last = size - 32, x = 1, a, b, c;
    for (uint64_t i = 0; i < n; i++) {
        x = (x ^ i) * 0x9e3779b97f4a7c15u;
        uint64_t from = x >> 55, to = ((x >> 40) & 511) + 512;
        if (from > last || to > last) break;
        memcpy(&a, buf + from + 8, 8);
        memcpy(buf + to + 8, &a, 8);
        memcpy(&b, buf + from + 16, 8);
        memcpy(buf + to + 16, &b, 8);
        memcpy(&c, buf + from + 24, 8);
        memcpy(buf + to + 24, &c, 8);
    }
    return x;
}

int main(int argc, char **argv) {
    uint8_t *buf = malloc(1056);
    for (int i = 0; i < 1056; i++) buf[i] = i * 7;
    uint64_t sum = run(buf, 1056, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 1056; i++) sum = sum * 31 + buf[i];
    printf("%llu\n", (unsigned long long)sum);
}
