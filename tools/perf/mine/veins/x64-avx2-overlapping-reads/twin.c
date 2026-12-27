#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Lane __attribute__((vector_size(32), aligned(4)));

__attribute__((noinline, target_clones("avx2", "default"))) static void step(const float *xs, const float *ws, float *out) {
    const Lane *x = (const Lane *)xs;
    Lane y = *(Lane *)out + x[0] * *(const Lane *)(ws + 3) - x[1] * *(const Lane *)(ws + 2);
    *(Lane *)out = y + x[2] * *(const Lane *)(ws + 1) - x[3] * *(const Lane *)ws;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    static float xs[7][32], ws[16], ys[8];
    uint32_t bits[8];
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (int i = 0; i < 224; i++) xs[i / 32][i % 32] = (float)(i * 29 % 101), ws[i % 16] = (float)(i % 5);
    for (uint64_t i = 0; i < n; i++) step(xs[i % 7], ws, ys);
    memcpy(bits, ys, sizeof bits);
    for (int i = 0; i < 8; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
