#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint8_t *data; uint64_t len, cap; } Buf;

__attribute__((noinline)) static void fill_block(Buf *b, uint8_t v) {
    if (b->cap < 512) abort();
    memset(b->data, v, 512);
    b->len = 512;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), acc = 0;
    Buf b = {malloc(512), 0, 512};
    if (!b.data) return 2;
    for (uint64_t i = 0; i < n; i++) {
        uint8_t v = (uint8_t)((i * 29 + 7) & 255);
        fill_block(&b, v);
        b.data[i & 511] = v ^ (uint8_t)((i * 13) & 255);
        acc = acc * 31 + b.data[(i * 17) & 511];
    }
    for (uint64_t i = 0; i < b.len; i++) acc = acc * 31 + b.data[i];
    printf("%llu\n", (unsigned long long)acc);
    free(b.data);
    return 0;
}
