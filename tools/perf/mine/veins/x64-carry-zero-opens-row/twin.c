#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static inline uint64_t row(uint64_t *t, uint64_t x, const uint64_t *y) {
    uint64_t c = 0, low;
    for (int i = 0; i < 4; i++) {
        unsigned __int128 p = (unsigned __int128)x * y[i] + t[i] + c;
        t[i] = (uint64_t)p;
        c = (uint64_t)(p >> 64);
    }
    low = t[0], t[0] = t[1], t[1] = t[2], t[2] = t[3], t[3] = c;
    return low;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint64_t x[4] = {3, 5, 7, 11}, y[4] = {13, 17, 19, 23};
    while (n--) {
        uint64_t t[4] = {x[0], x[1], x[2], x[3]};
        uint64_t a = row(t, x[0], y), b = row(t, x[1], y), c = row(t, x[2], y);
        for (int i = 0; i < 4; i++) x[i] = y[i];
        y[0] = t[0] ^ a, y[1] = t[1] ^ b, y[2] = t[2] ^ c, y[3] = t[3];
    }
    for (int j = 0; j < 64; j++)
        sum = sum * 31 + (((j < 32 ? x[j / 8] : y[j / 8 - 4]) >> (j % 8 * 8)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
