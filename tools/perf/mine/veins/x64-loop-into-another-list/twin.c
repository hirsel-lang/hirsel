#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static __attribute__((noinline)) void turn(const double *top, const double *low, double *out, uint64_t n) {
    for (uint64_t i = 0; i < n; i++) out[i] = top[i] / low[i];
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = n;
    double top[64], s[128] = {0}, *xs = s, *ys = s + 64;
    for (uint64_t i = 0; i < 64; i++) {
        top[i] = 3.7;
        xs[i] = 1.3 + (double)(i * i);
    }
    for (uint64_t i = 0; i < n; i++) {
        turn(top, xs, ys, 64);
        turn(top, ys, xs, 64);
    }
    uint8_t bytes[1024];
    memcpy(bytes, s, 1024);
    for (int i = 0; i < 1024; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
