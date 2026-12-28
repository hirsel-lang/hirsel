#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static void paint(uint32_t *row, uint64_t start, uint32_t color, uint64_t count) {
    for (uint64_t i = 0; i < count; i++) row[start + i] = color;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[argc - 1], 0, 10), sum = 0;
    uint32_t *row = calloc(1024, 4);
    for (uint64_t i = 0; i < n; i++) {
        paint(row, i % 3, (uint32_t)(i * 2654435761u), 1000 + i % 22);
        sum = sum * 31 + row[(i * 37) % 1024];
    }
    printf("%llu\n", (unsigned long long)sum);
}
