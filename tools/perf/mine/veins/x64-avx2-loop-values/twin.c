#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Lane __attribute__((vector_size(32)));

__attribute__((noinline, target_clones("avx2", "default"))) static void run(uint64_t n, float *out) {
    Lane x = {.11f, .12f, .13f, .14f, .15f, .16f, .17f, .18f};
    Lane y = {.21f, .22f, .23f, .24f, .25f, .26f, .27f, .28f};
    Lane z = {.31f, .32f, .33f, .34f, .35f, .36f, .37f, .38f};
    for (uint64_t i = 0; i < n; i++) {
        x = 3.7f * x * (1.f - x);
        y = 3.8f * y * (1.f - y);
        z = 3.9f * z * (1.f - z);
    }
    memcpy(out, &x, 32);
    memcpy(out + 8, &y, 32);
    memcpy(out + 16, &z, 32);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    float out[24];
    uint32_t bits[24];
    uint64_t sum = 0;
    run(strtoull(argv[1], 0, 10), out);
    memcpy(bits, out, sizeof bits);
    for (int i = 0; i < 24; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
