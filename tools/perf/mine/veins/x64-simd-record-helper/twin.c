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

typedef struct { Lane x, y, z; } Wide;
static Wide cross(Wide a, Wide b) {
    return (Wide){a.y*b.z - a.z*b.y, a.z*b.x - a.x*b.z, a.x*b.y - a.y*b.x};
}
static Wide add(Wide a, Wide b) { return (Wide){a.x+b.x, a.y+b.y, a.z+b.z}; }
#define SPLAT(x) {x,x,x,x}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Wide v = {SPLAT(1.f), SPLAT(.1f), SPLAT(.2f)};
    Wide q = {{.01f,.02f,.03f,.04f}, SPLAT(0.f), SPLAT(.02f)};
    for (uint64_t i = 0; i < n; i++) v = add(v,cross(q,add(v,cross(q,v))));
    output(v.x);
}
