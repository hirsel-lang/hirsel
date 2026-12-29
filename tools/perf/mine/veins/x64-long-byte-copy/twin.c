#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>


int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t *a = malloc(32768), *b = calloc(32768, 1);
    if (!a || !b) return 2;
    for (uint64_t i = 0; i < 32768; i++) a[i] = (uint8_t)((i * 73 + (i >> 8) * 17 + 3) & 255);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t off = i & 8191, len = 8192 + ((i * 37) & 8191);
        memcpy(b, a + off, len);
        a[(i * 53) & 16383] = b[(i * 29) & 8191] ^ (uint8_t)(i & 255);
    }
    for (int i = 0; i < 32768; i++) sum = sum * 31 + b[i];
    for (int i = 0; i < 32768; i++) sum = sum * 31 + a[i];
    printf("%llu\n", (unsigned long long)sum);
    free(a);
    free(b);
    return 0;
}
