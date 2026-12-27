#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t Eight __attribute__((vector_size(32)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t dst[8];
    Eight v = {3, 5, 7, 11, 13, 17, 19, 23};
    for (uint64_t i = 0; i < n; i++) {
        size_t count = (i & 7) + 1;
        if (count > 8) abort();
        memcpy(dst, &v, count * sizeof(*dst));
        v += dst[count - 1] ^ (uint32_t)i;
    }
    uint8_t bytes[32];
    memcpy(bytes, &v, 32);
    uint64_t sum = 0;
    for (unsigned i = 0; i < 32; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
