#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint8_t tag; uint32_t small; uint64_t a, b; } Val;

__attribute__((noinline)) static uint64_t kernel(const Val *xs, uint64_t len, uint64_t reps) {
    uint64_t sum = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            uint64_t v = 1;
            if (xs[i].tag == 1) v = xs[i].small;
            else if (xs[i].tag == 2) v = xs[i].a + xs[i].b;
            sum += v;
        }
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    Val xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        uint64_t m = i % 3;
        xs[i] = (Val){ (uint8_t)m, (uint32_t)(i * 11), i * 3, i * 5 };
    }
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
