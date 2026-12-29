#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint32_t a; uint8_t b, c; } Row;

static Row rows[256];

__attribute__((noinline))
static Row *copy_rows(void) {
    Row *to = malloc(sizeof rows);
    memcpy(to, rows, sizeof rows);
    return to;
}

int main(int argc, char **argv) {
    for (int i = 0; i < 256; i++) rows[i] = (Row){(uint32_t)i * 7, (uint8_t)i, 1};
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        Row *to = copy_rows();
        to[i & 255].a = (uint32_t)sum;
        Row row = to[sum & 255];
        sum = sum * 31 + row.a + row.b + i;
        free(to);
    }
    printf("%llu\n", (unsigned long long)sum);
}
