#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { const uint8_t *data; uint64_t len, at, state; } Decoder;

__attribute__((noinline, noclone, optimize("no-optimize-sibling-calls")))
static uint64_t turn(Decoder *d, uint64_t depth) {
    uint64_t i = d->at & 63;
    if (i >= d->len) abort();
    d->state = (d->state << 5 | d->state >> 59) ^ d->data[i];
    d->at += 1;
    if (depth == 0) return d->state;
    return turn(d, depth - 1) ^ depth;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t data[64];
    for (int i = 0; i < 64; i++) data[i] = i * 37 & 255;
    Decoder d = {data, 64, 0, 1};
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + turn(&d, i & 7);
    printf("%lu\n", (unsigned long)sum);
}
