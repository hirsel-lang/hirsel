#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline))
void copy_chunk(uint8_t *dst, uint64_t dlen, const uint8_t *src, uint64_t slen, uint64_t off, uint64_t len) {
    if (off > slen || len > slen - off || len > dlen) abort();
    memcpy(dst, src + off, len);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t *a = malloc(1024), *b = calloc(1024, 1);
    if (!a || !b) return 2;
    for (uint64_t i = 0; i < 1024; i++) a[i] = (uint8_t)((i * 73 + 17) & 255);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t off = 1 + (i & 31), len = 256 + ((i * 37) & 255);
        copy_chunk(b, 1024, a, 1024, off, len);
        a[(i * 53) & 1023] = b[(i * 29) & 255] ^ (uint8_t)(i & 255);
    }
    for (int i = 0; i < 1024; i++) sum = sum * 31 + b[i];
    for (int i = 0; i < 1024; i++) sum = sum * 31 + a[i];
    printf("%llu\n", (unsigned long long)sum);
    free(a);
    free(b);
    return 0;
}
