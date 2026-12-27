#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t *block = malloc(4096);
    if (!block) return 1;
    memset(block, 0, 4096);
    for (uint64_t i = 0; i < n; i++) {
        memset(block, (uint8_t)i, 4096);
        uint64_t at = i * 97 & 4095;
        block[at] += (uint8_t)sum;
        sum = sum * 31 + block[at];
    }
    for (unsigned i = 0; i < 4096; i++) sum = sum * 31 + block[i];
    printf("%llu\n", (unsigned long long)sum);
}
