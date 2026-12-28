#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    (void)argc;
    uint64_t n = strtoull(argv[1], 0, 10), size = 1000000, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t *volatile block = malloc(size * 4);
        uint32_t *xs = block;
        for (uint64_t j = 0; j < size; j++) xs[j] = (uint32_t)i ^ 0x01020304;
        xs = block;
        for (uint64_t j = 0; j < size; j++) sum = sum * 31 + xs[j];
        free(block);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
