#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("bmi2"), noinline)) static uint64_t run(const uint64_t *t, uint64_t n) {
    uint64_t a = 1, b = 2, c = 3;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t x = t[a >> 56], y = t[b >> 56], z = t[c >> 56];
        a = (a << (x & 63)) + x;
        b = (b << (y & 63)) + y;
        c = (c << (z & 63)) + z;
    }
    return (a * 31 + b) * 31 + c;
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("bmi2")) return 2;
    static uint64_t t[256];
    for (uint64_t i = 0; i < 256; i++) t[i] = (i + 1) * 0x9e3779b97f4a7c15;
    printf("%llu\n", (unsigned long long)run(t, strtoull(argv[1], 0, 10)));
}
