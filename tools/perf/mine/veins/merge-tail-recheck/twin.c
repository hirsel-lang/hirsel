#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint8_t *merge(const uint8_t *a, size_t na, const uint8_t *b, size_t nb, size_t *used) {
    if (na > SIZE_MAX - nb) abort();
    uint8_t *dst = malloc(na + nb);
    if (!dst) abort();
    size_t i = 0, j = 0;
    while (i < na && j < nb) {
        if (i >= na || j >= nb || i + j >= na + nb) abort();
        if (a[i] < b[j]) { dst[i+j] = a[i]; ++i; }
        else { dst[i+j] = b[j]; ++j; }
    }
    if (j > nb || i > na) abort();
    for (; j < nb; ++j) dst[i+j] = b[j];
    *used = i + nb;
    return dst;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t sum = 0;
    for (uint64_t r = 0; r < n; ++r) {
        size_t used;
        uint8_t *dst = merge((uint8_t[]){1,5,9,17}, 4, (uint8_t[]){2,6,8,21}, 4, &used);
        for (size_t i = 0; i < used; ++i) sum = sum * 31 + ((unsigned char *)dst)[i];
        free(dst);
    }
    printf("%u\n", sum);
}
