#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Lane __attribute__((vector_size(16)));
typedef uint32_t Bits __attribute__((vector_size(16)));

static Lane magnitude(Lane v) { return (Lane)((Bits)v & 0x7fffffffu); }

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Lane v = {1, 2, 3, 4}, a = {.25f, 7, 1.5f, 3}, b = {2, .5f, 6, 1.25f};
    for (uint64_t i = 0; i < n; i++) {
        Lane x = magnitude(v - a), y = magnitude(x - b), z = magnitude(y - a);
        v = x * y + z * (b - x);
        v = v / (a + magnitude(v));
    }
    float sum = (v[0] + v[1]) + (v[2] + v[3]);
    uint32_t bits;
    memcpy(&bits, &sum, sizeof bits);
    printf("%u\n", bits);
}
