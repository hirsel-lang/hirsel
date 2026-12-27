#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Lane __attribute__((vector_size(32)));

__attribute__((noinline, target_clones("avx2", "default"))) static void run(uint64_t n, float *a) {
    Lane x0, x1, x2, b;
    memcpy(&x0, a + 1, 32), memcpy(&x1, a + 2, 32), memcpy(&x2, a + 3, 32);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t p = (i & 7) * 8;
        memcpy(&b, a + p, 32);
        x0 = x0 + a[p + 8] * b;
        x1 = x1 + a[p + 9] * b;
        x2 = x2 + a[p + 10] * b;
    }
    memcpy(a, &x0, 32), memcpy(a + 8, &x1, 32), memcpy(a + 16, &x2, 32);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    float a[72];
    uint32_t bits[24];
    uint64_t sum = 0;
    for (int i = 0; i < 72; i++) a[i] = (float)(i % 7) * 0.125f;
    run(strtoull(argv[1], 0, 10), a);
    memcpy(bits, a, sizeof bits);
    for (int i = 0; i < 24; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
