#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { float x, y, z; } Vec;
static Vec cross(Vec a, Vec b) {
    return (Vec){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x};
}
static Vec add(Vec a, float s, Vec b) {
    return (Vec){a.x + s * b.x, a.y + s * b.y, a.z + s * b.z};
}
static Vec rotate(Vec q, float w, Vec v) { return add(v, 2.0f, cross(q, add(cross(q, v), w, v))); }
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    Vec v = {1.0f, 2.0f, 3.0f};
    volatile float qx = 0.48f, qy = 0.0f, qz = 0.6f, qw = 0.64f;
    Vec q = {qx, qy, qz};
    float w = qw;
    for (uint64_t n = strtoull(argv[1], NULL, 10); n > 0; n--) v = rotate(q, w, v);
    uint32_t b[3];
    memcpy(b, &v, sizeof b);
    printf("%u %u\n", b[0] ^ b[1], b[2]);
}
