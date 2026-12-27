#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Four __attribute__((vector_size(16)));
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Four a = {.25f, .5f, .75f, 1.f};
    Four total = {1,2,3,4};
    for (uint64_t i = 0; i < n; i++) {
        total += a;
    }
    uint8_t lanes[16];
    memcpy(lanes, &total, 16);
    uint64_t sum = 0;
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
