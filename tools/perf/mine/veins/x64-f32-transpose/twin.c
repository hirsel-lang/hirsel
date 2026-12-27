#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Lane __attribute__((vector_size(16)));

static void output(Lane v) {
    float x = (v[0] + v[1]) + (v[2] + v[3]);
    uint32_t bits;
    memcpy(&bits, &x, sizeof bits);
    printf("%u\n", bits);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Lane x = {1,1,1,1}, y = {2,2,2,2}, z = {3,3,3,3}, w = {4,4,4,4};
    Lane inc = {1,2,3,4};
    for (uint64_t i = 0; i < n; i++) {
        Lane a = __builtin_shufflevector(x,y,0,4,1,5), b = __builtin_shufflevector(z,w,0,4,1,5);
        Lane c = __builtin_shufflevector(x,y,2,6,3,7), d = __builtin_shufflevector(z,w,2,6,3,7);
        x = __builtin_shufflevector(a,b,0,1,4,5) + inc;
        y = __builtin_shufflevector(a,b,2,3,6,7);
        z = __builtin_shufflevector(c,d,0,1,4,5);
        w = __builtin_shufflevector(c,d,2,3,6,7);
    }
    output(x);
}
