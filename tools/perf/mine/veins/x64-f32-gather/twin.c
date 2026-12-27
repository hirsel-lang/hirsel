#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Lane __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    float x[64];
    for (uint64_t i = 0; i < 64; ++i) x[i] = ((float)((i & 15) * 2) - 15) * (float)(i / 16 + 1);
    Lane total = {1, 3, 5, 7};
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t j = i & 15;
        total += (Lane){x[j], x[j + 16], x[j + 32], x[j + 48]};
    }
    unsigned char bytes[16];
    memcpy(bytes, &total, sizeof bytes);
    uint64_t sum = 0;
    for (int i = 0; i < 16; ++i) sum = sum * 31 + bytes[i];
    printf("%" PRIu64 "\n", sum);
}
