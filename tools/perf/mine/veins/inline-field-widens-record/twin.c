#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { float speed[2]; uint16_t p1, p2; uint8_t kind; } Row;
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 32768;
    Row *rows = malloc(len * sizeof(Row));
    uint32_t x = 1;
    for (uint32_t i = 0; i < 65536; i++)
        rows[i] = (Row){{0.5f, 1.5f}, (uint16_t)(i * 7), (uint16_t)(i * 13), (uint8_t)(i * 5)};
    for (uint64_t i = 0; i < n; i++) {
        uint32_t at = x >> 8 & 65535, to = i & 65535, bits;
        if (at >= len || to >= len) abort();
        Row row = rows[at];
        x = (x * 1664525u ^ ((uint32_t)row.p2 << 8 | row.kind)) + row.p1;
        memcpy(&bits, &row.speed[i & 1], 4);
        x += bits;
        rows[at] = rows[to];
        rows[to] = row;
    }
    printf("%u\n", x);
}
