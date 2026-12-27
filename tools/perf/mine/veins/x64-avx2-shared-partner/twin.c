#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((target("avx2"), noinline)) static void run(float *xs, uint64_t n) {
    __m256 flip = _mm256_set1_ps(xs[64]), v[3];
    memcpy(v, xs, sizeof v);
    __m256 a = v[0], b = v[1], c = v[2];
    for (uint64_t i = 0; i < n; i++) {
        __m256 r = _mm256_loadu_ps(xs + (i & 7) * 8);
        a = _mm256_add_ps(_mm256_mul_ps(a, flip), r);
        b = _mm256_add_ps(_mm256_mul_ps(b, flip), r);
        c = _mm256_add_ps(_mm256_mul_ps(c, flip), r);
    }
    __m256 last[] = {a, b, c};
    memcpy(xs, last, sizeof last);
}

int main(int argc, char **argv) {
    union { float f[72]; uint32_t bits[72]; } xs;
    uint64_t sum = 0;
    for (int i = 0; i < 72; i++) xs.f[i] = i < 64 ? i * 29 % 101 : -1;
    run(xs.f, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 72; i++) sum = sum * 31 + xs.bits[i];
    printf("%lu\n", (unsigned long)sum);
}
