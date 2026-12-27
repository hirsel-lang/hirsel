#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define L(x, k) ((x) << (k) | (x) >> (64 - (k)))

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7, h = 8;
    uint64_t x = n, y = 9, z = 10, w = 11;
    for (uint64_t i = 0; i < n; i++) {
        x = L(x ^ i, 7);
        y = (y ^ x) + z;
        z = L(z ^ w, 9);
        w = (w ^ y) + x;
        if ((w & 1023) == 0) {
            a = (a ^ b) + x, b = (b ^ c) + y, c = (c ^ d) + z, d = (d ^ e) + w;
            e = (e ^ f) + x, f = (f ^ g) + y, g = (g ^ h) + z, h = (h ^ a) + w;
        }
    }
    uint64_t v[12] = {a, b, c, d, e, f, g, h, x, y, z, w}, sum = 0;
    for (int i = 0; i < 12; i++) sum = L(sum, 5) + v[i];
    printf("%lu\n", sum);
}
