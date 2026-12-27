#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Lane __attribute__((vector_size(16)));
typedef int Mask __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Lane a = {1,2,3,4}, b = {.75f,4,1,3.5f}, step = {.25f,.125f,.5f,.375f};
    for (uint64_t i = 0; i < n; i++) {
        Mask take = a < b;
        Lane lo = (Lane)((take & (Mask)a) | (~take & (Mask)b));
        Lane hi = (Lane)((take & (Mask)b) | (~take & (Mask)a));
        a = lo + step;
        b = hi + .0625f;
    }
    Lane d = a + b;
    float x = d[0] + d[1] + d[2] + d[3];
    uint32_t bits;
    memcpy(&bits, &x, sizeof bits);
    printf("%u\n", bits);
}
