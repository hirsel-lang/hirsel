#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((target("avx2"), noinline)) static void run(float *xs, uint64_t n) {
    __m256 half = _mm256_set1_ps(.5f), v[6];
    memcpy(v, xs, sizeof v);
    __m256 a = v[0], b = v[1], c = v[2], d = v[3], e = v[4], f = v[5];
    for (uint64_t i = 0; i < n; i++) {
        a = _mm256_add_ps(_mm256_mul_ps(a, half), _mm256_loadu_ps(xs + (i & 7) * 8));
        b = _mm256_add_ps(_mm256_mul_ps(b, half), a);
        c = _mm256_add_ps(_mm256_mul_ps(c, half), b);
        d = _mm256_add_ps(_mm256_mul_ps(d, half), c);
        e = _mm256_add_ps(_mm256_mul_ps(e, half), d);
        f = _mm256_add_ps(_mm256_mul_ps(f, half), e);
    }
    __m256 last[] = {a, b, c, d, e, f};
    memcpy(xs, last, sizeof last);
}

int main(int argc, char **argv) {
    union { float f[64]; uint32_t bits[64]; } xs;
    uint64_t sum = 0;
    for (int i = 0; i < 64; i++) xs.f[i] = i * 29 % 101;
    run(xs.f, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 64; i++) sum = sum * 31 + xs.bits[i];
    printf("%lu\n", (unsigned long)sum);
}
