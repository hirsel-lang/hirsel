#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t U __attribute__((vector_size(16)));
typedef int32_t V __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    V x = {-700, 5017, -47, 43}, y = {51, -61, -33, 127};
    V step = {3571, 2029, 65539, 73};
    for (uint64_t i = 0; i < n; i++) {
        x = (x ^ ((x ^ y) & (x < y))) ^ step;
        y = (V)((U)y + (U)x);
    }
    uint8_t bytes[16];
    memcpy(bytes, &x, sizeof bytes);
    for (int i = 0; i < 16; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
