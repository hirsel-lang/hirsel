#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t V __attribute__((vector_size(32)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    V step = {65537, 12289, 40009, 7, 149, 53, 89, 29};
    V x = {3, 5, 23, 41, 91, 11, 25, 117};
    for (uint64_t i = 0; i < n; i++)
        x = __builtin_shufflevector(x, x, 7, 6, 5, 4, 3, 2, 1, 0) + step;
    uint8_t bytes[32];
    memcpy(bytes, &x, sizeof bytes);
    for (int i = 0; i < 32; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
