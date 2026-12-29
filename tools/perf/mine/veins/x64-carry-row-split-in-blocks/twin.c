#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <x86intrin.h>

typedef unsigned long long word;

static __attribute__((noinline)) void cross(word a[4], uint64_t n) {
    word a0 = a[0], a1 = a[1], a2 = a[2], a3 = a[3];
    for (uint64_t i = 0; i < n; i++) {
        word h01, h02, h03, h12, h13, h23, x2, y3, y4, y5, y6;
        word l01 = _mulx_u64(a0, a1, &h01), l02 = _mulx_u64(a0, a2, &h02), l03 = _mulx_u64(a0, a3, &h03);
        word l12 = _mulx_u64(a1, a2, &h12), l13 = _mulx_u64(a1, a3, &h13), l23 = _mulx_u64(a2, a3, &h23);
        unsigned char c = _addcarry_u64(0, h01, l02, &x2);
        c = _addcarry_u64(c, h02, l03, &y3);
        c = _addcarry_u64(c, h03, l13, &y4);
        c = _addcarry_u64(c, h13, l23, &y5);
        _addcarry_u64(c, h23, 0, &y6);
        a0 = l01 ^ y5 ^ l12, a1 = x2 ^ y6 ^ h12, a2 = y3, a3 = y4;
    }
    a[0] = a0, a[1] = a1, a[2] = a2, a[3] = a3;
}

int main(int argc, char **argv) {
    word r[4] = {3, 5, 7, 11};
    cross(r, strtoull(argv[1], 0, 10));
    printf("%llu %llu %llu %llu\n", r[0], r[1], r[2], r[3]);
}
