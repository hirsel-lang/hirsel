#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct turn { float x, y, z, w; };
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    float (*rows)[4] = malloc(64 * sizeof *rows);
    struct turn *to = malloc(64 * sizeof *to);
    if (!rows || !to) abort();
    for (int k = 0; k < 64; k++) {
        for (int j = 0; j < 4; j++) rows[k][j] = j + 1;
        to[k] = (struct turn){5, 6, 7, 8};
    }
    for (uint64_t i = 0; i < n; i++) {
        float *r = rows[(i * 5 + 1) & 63];
        to[i & 63] = (struct turn){r[0], r[1], r[2], r[3]};
        uint32_t t[4];
        memcpy(t, &to[(i + 32) & 63], sizeof t);
        uint32_t low = t[0] + 3 * (t[1] >> 3), high = t[2] + 5 * (t[3] >> 4);
        uint32_t next = (low ^ high >> 1) & 0x3fffffff;
        memcpy(&r[i & 3], &next, sizeof next);
    }
    unsigned char *b = (unsigned char *)to;
    for (int k = 0; k < 1024; k++) sum = sum * 31 + b[k];
    printf("%lu\n", (unsigned long)sum);
}
