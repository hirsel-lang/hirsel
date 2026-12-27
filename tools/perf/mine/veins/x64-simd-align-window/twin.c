#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t Four __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Four a = {1,2,3,4}, b = {5,6,7,8};
    for (uint64_t i = 0; i < n; i++) {
        Four c = __builtin_shufflevector(a, b, 1, 2, 3, 4);
        a = b;
        b += c;
    }
    uint8_t lanes[32];
    memcpy(lanes, &a, 16);
    memcpy(lanes + 16, &b, 16);
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
