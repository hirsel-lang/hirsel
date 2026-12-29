#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t w0, w1, w2, w3, w4, w5, w6, w7; } Block;

__attribute__((noinline)) static uint64_t kernel(const Block *src, Block *dst, uint64_t len, uint64_t reps) {
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            Block b = src[i];
            b.w0 += b.w7;
            dst[i] = b;
        }
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; i++) sum += dst[i].w0 ^ dst[i].w4;
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    Block src[128], dst[128];
    for (uint64_t i = 0; i < 128; i++) {
        src[i] = (Block){ i+1, i+2, i+3, i+4, i+5, i+6, i+7, i+8 };
        dst[i] = (Block){0};
    }
    printf("%llu\n", (unsigned long long)kernel(src, dst, 128, n));
}
