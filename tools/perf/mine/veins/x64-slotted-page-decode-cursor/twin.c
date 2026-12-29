#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint16_t word(const uint8_t *b, size_t i) {
    uint16_t x;
    memcpy(&x, b + i, 2); return x;
}
static uint64_t decode(const uint8_t *b, size_t len) {
    uint64_t end = len - 6, at = 0, sum = 0;
    for (unsigned i = 0; i < 3; i++) {
        if (word(b, end + 2 * i) != at || at + 2 > end) return 0;
        uint64_t cell = at + 2 + word(b, at);
        if (cell + 3 > end || b[cell] != 0) return 0;
        uint64_t width = word(b, cell + 1);
        at = cell + 3 + width;
        if (at > end || (i == 2 && at != end)) return 0;
        sum = sum * 31 + width;
    }
    return sum;
}
int main(int argc, char **argv) {
    uint8_t b[] = {0,0,0,3,0,0,0,0, 0,0,0,3,0,0,0,0, 0,0,0,3,0,0,0,0, 0,0,8,0,16,0};
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        b[(i % 3) * 8] = (((sum >> 9) ^ i) & 1) * 3;
        sum = sum * 31 + decode(b, sizeof b);
    }
    printf("%llu\n", (unsigned long long)sum);
}
