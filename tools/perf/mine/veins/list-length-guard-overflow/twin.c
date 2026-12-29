#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) uint32_t mix(const uint32_t *xs, uint64_t n) {
    uint32_t h = 7;
    for (uint64_t j = 0; j + 4 <= n; j += 4) h = (h ^ xs[j]) * 31;
    return h;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t *xs = malloc(16384), h = 1;
    for (uint32_t i = 0; i < 4096; i++) xs[i] = i * 2654435761u;
    for (uint64_t i = 0; i < n; i++) {
        h = h * 33 + mix(xs, 4096);
        xs[i * 4 & 4095] = h;
    }
    printf("%u\n", h);
}
