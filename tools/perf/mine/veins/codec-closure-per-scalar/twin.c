#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint8_t *b;
static uint64_t len, cap = 64;
static void put(const void *x, uint64_t n) {
    if (cap - len < n) { cap = cap * 2 + n; b = realloc(b, cap); }
    memcpy(b + len, x, n);
    len += n;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    b = malloc(cap);
    for (uint64_t i = 0; i < n; ++i) {
        uint32_t at = sum;
        uint8_t on = (i & 1) == 0;
        float size = 1.5f;
        len = 0;
        put(&i, 8); put(&at, 4); put(&on, 1); put(&size, 4);
        sum = sum * 31 + b[i % 17];
    }
    for (uint64_t i = 0; i < len; ++i) sum = sum * 31 + b[i];
    printf("%lu\n", (unsigned long)sum);
}
