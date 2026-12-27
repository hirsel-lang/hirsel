#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef __m256 V;
static struct { V points[4], arm[4], speed; } rows[64];
__attribute__((target("avx2"))) static void pass(void) {
    V keep = _mm256_set1_ps(0.8f);
    for (int k = 0; k < 64; k++) {
        V speed = rows[k].speed;
        for (int j = 0; j < 4; j++) {
            V point = rows[k].points[j], arm = rows[k].arm[j];
            rows[k].points[j] = _mm256_sub_ps(_mm256_mul_ps(point, keep), _mm256_mul_ps(speed, arm));
            speed = _mm256_add_ps(_mm256_mul_ps(speed, keep), _mm256_mul_ps(point, arm));
        }
        rows[k].speed = speed;
    }
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (int k = 0; k < 64; k++)
        for (int i = 0; i < 72; i++) ((float *)&rows[k])[i] = i / 32 == 1 ? 0.6f : i % 8 + 1;
    while (n--) pass();
    static uint32_t bits[4608];
    memcpy(bits, rows, sizeof bits);
    for (int i = 0; i < 4608; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
