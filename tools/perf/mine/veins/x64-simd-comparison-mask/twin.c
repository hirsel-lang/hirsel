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
    uint8_t lanes[32];
    memcpy(lanes, &a, 16);
    memcpy(lanes + 16, &b, 16);
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
