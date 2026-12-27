#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t len = 8, x = 0;
    uint8_t *bits = malloc(len);
    for (uint64_t k = 0; k < len; k++) bits[k] = k != 3;
    __asm__("" : "+r"(len) : : "memory");
    for (uint64_t i = 0; i < n; i++) {
        uint64_t end = 5 + (i & 3), k = x & 7;
        while (k < end) {
            if (k >= len) abort();
            if (bits[k] != 1) break;
            k++;
        }
        x = k < end ? k ^ i : i;
    }
    printf("%lu\n", x);
}
