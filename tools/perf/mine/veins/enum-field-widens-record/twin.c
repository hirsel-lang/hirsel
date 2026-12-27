#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint8_t kind; uint16_t p1; uint32_t p2; } Op;
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 16384;
    Op *ops = malloc(len * sizeof(Op));
    uint32_t x = 1;
    for (uint32_t i = 0; i < 32768; i++) ops[i] = (Op){i & 3, (uint16_t)(i * 7), i * 13};
    for (uint64_t i = 0; i < n; i++) {
        if ((x >> 9 & 32767) >= len) abort();
        Op op = ops[x >> 9 & 32767];
        x = (x * 1664525u ^ op.p2) + op.p1;
        if (op.kind == 1) x = ~x;
    }
    printf("%u\n", x);
}
