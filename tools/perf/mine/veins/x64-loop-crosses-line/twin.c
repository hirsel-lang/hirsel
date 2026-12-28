#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint32_t fold(const uint32_t *row, uint64_t rows, const uint32_t *value,
    const uint32_t *column, uint64_t entries, const uint32_t *x, uint64_t size, uint64_t n) {
    uint32_t sum = 7;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t u = i & 63;
        if (u + 1 >= rows) abort();
        uint64_t end = row[u + 1];
        for (uint64_t k = row[u]; k < end && k < entries; k++) {
            if (column[k] >= size) abort();
            sum += value[k] * x[column[k]];
        }
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint32_t row[65] = {0}, value[256], column[256];
    for (uint64_t i = 0; i < 256; i++) {
        row[i / 4 + 1] = i + 1;
        value[i] = i * 7;
        column[i] = i * 37 & 255;
    }
    uint64_t n = strtoull(argv[1], 0, 10);
    printf("%u\n", fold(row, 65, value, column, 256, value, 256, 5) ^ fold(row, 65, value, column, 256, value, 256, n));
}
