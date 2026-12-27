#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef uint8_t Lane __attribute__((vector_size(32), aligned(1)));

__attribute__((noinline, target_clones("avx2", "default"))) static uint64_t find(const uint8_t *xs, uint64_t len, uint8_t byte) {
    uint64_t i = 0, w[4];
    for (; i <= len - 128; i += 128) {
        const Lane *x = (const Lane *)(xs + i);
        Lane hit = (Lane)((x[0] == byte) | (x[1] == byte) | (x[2] == byte) | (x[3] == byte));
        memcpy(w, &hit, 32);
        if (w[0] | w[1] | w[2] | w[3]) break;
    }
    return i;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *xs = malloc(4096);
    memset(xs, 1, 4096);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = (i * 41 & 1023) + 3072;
        xs[at] = 2;
        sum = sum * 31 + find(xs, 4096, 2);
        xs[at] = 1;
    }
    printf("%lu\n", (unsigned long)sum);
}
