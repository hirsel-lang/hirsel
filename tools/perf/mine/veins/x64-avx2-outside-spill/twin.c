#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef uint32_t lanes __attribute__((vector_size(32), aligned(4)));

__attribute__((target_clones("avx2","default")))
static void run(uint32_t *c, uint64_t n) {
    const lanes *p = (const lanes *)c;
    lanes k0 = p[0], k1 = p[1], k2 = p[2], k3 = p[3], k4 = p[4], k5 = p[5], k6 = p[6], k7 = p[7];
    for (uint64_t i = 0; i < n; i++) {
        lanes *at = (lanes *)(c + 64 + (i & 31) * 8), v = *at;
        v = (v + k0) ^ k1;
        v = (v + k2) ^ k3;
        v = (v + k4) ^ k5;
        v = (v + k6) ^ k7;
        *at = v;
    }
}

int main(int argc, char **argv) {
    static uint32_t c[320];
    if (argc != 2) return 2;
    for (uint64_t i = 0; i < 320; i++) c[i] = i * 2654435761u;
    run(c, strtoull(argv[1], 0, 10));
    uint64_t sum = 0;
    for (int i = 0; i < 320; i++) sum = sum * 31 + c[i];
    printf("%lu\n", (unsigned long)sum);
}
