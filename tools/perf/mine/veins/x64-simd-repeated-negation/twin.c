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
    typedef int Mask __attribute__((vector_size(16)));
    Lane v = {1,2,3,4}, step = {.25f,.125f,-.5f,.375f};
    for (uint64_t i = 0; i < n; i++) {
        Lane raw = v - step;
        Mask take = raw > -v;
        v = (Lane)((take & (Mask)raw) | (~take & (Mask)(-v)));
    }
    output(v);
}
