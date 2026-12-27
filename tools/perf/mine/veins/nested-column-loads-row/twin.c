#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct part { float x, y; };
struct row { struct part a[8], b; };
static void cross(float *o, struct part a, struct part b, struct part c, struct part d) {
    o[0] = a.x + b.y, o[1] = b.x - c.y, o[2] = c.x + d.y, o[3] = d.x - a.y;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 7;
    struct row *t = malloc(64 * sizeof *t);
    if (!t) abort();
    for (int i = 0; i < 64; i++) {
        for (int j = 0; j < 8; j++) t[i].a[j] = (struct part){0, 1};
        t[i].b = (struct part){0, 1};
    }
    for (uint64_t i = 0; i < n; i++) {
        float o[4];
        t[i & 63].b.x = (float)(sum & 65535);
        cross(o, t[i & 63].b, t[(i + 9) & 63].b, t[(i + 18) & 63].b, t[(i + 27) & 63].b);
        uint32_t w[4];
        memcpy(w, o, 16);
        for (int j = 0; j < 4; j++) sum = sum * 31 + w[j];
    }
    printf("%lu\n", (unsigned long)sum);
    free(t);
}
