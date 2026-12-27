#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <x86intrin.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    unsigned long long a = 0x9e3779b97f4a7c15, b = 1, c = 0xbf58476d1ce4e5b9, d = 7, held = 0;
    unsigned long long e = 0x94d049bb133111eb, f = 0xfffffffffffffffe, g = 3, h = 0xe7037ed1a0b428db;
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        unsigned long long p, q, r, s;
        unsigned char carry = _addcarry_u64(held != 0, a, e, &p);
        carry = _addcarry_u64(carry, b, f, &q);
        carry = _addcarry_u64(carry, c, g, &r);
        held = _addcarry_u64(carry, d, h, &s);
        a = e, b = f, c = g, d = h;
        e = p, f = q, g = r, h = s;
    }
    uint64_t w[9] = {a, b, c, d, e, f, g, h, held}, sum = 0;
    for (int i = 0; i < 72; i++) sum = sum * 31 + (w[i / 8] >> i % 8 * 8 & 255);
    printf("%llu\n", (unsigned long long)sum);
}
