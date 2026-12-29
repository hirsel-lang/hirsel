#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t a, b; } Pair;

__attribute__((noinline)) static uint64_t kernel(const Pair *src, Pair *dst, uint64_t len, uint64_t reps) {
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            Pair p = src[i];
            dst[i] = (Pair){ p.a + p.b, p.b ^ p.a };
        }
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; i++) sum += dst[i].a ^ dst[i].b;
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    Pair src[256], dst[256];
    for (uint64_t i = 0; i < 256; i++) {
        src[i] = (Pair){ i * 11ULL + 1ULL, i * 13ULL + 7ULL };
        dst[i] = (Pair){ 0, 0 };
    }
    printf("%llu\n", (unsigned long long)kernel(src, dst, 256, n));
}
