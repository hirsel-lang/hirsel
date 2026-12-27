#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t row[640];
    for (unsigned i = 0; i < 640; i++) row[i] = i;
    for (uint64_t i = 0; i < n; i++) {
        size_t start = (i & 1) * 320, width = 256 + (i & 31);
        row[start] += (uint8_t)i;
        memmove(row + 320 - start, row + start, width);
    }
    uint64_t sum = 0;
    for (unsigned i = 0; i < 640; i++) sum = sum * 31 + row[i];
    printf("%llu\n", (unsigned long long)sum);
}
