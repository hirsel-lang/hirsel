#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    int32_t y[] = {19,-7,11,-23,35,-29,-5,37};
    uint32_t x = 89129;
    for (uint64_t i = 0; i < n; i++) {
        unsigned j = i & 3;
        int32_t a;
        if (__builtin_add_overflow(y[j], y[j+1], &a)) abort();
        if (__builtin_add_overflow(a, y[j+2], &a)) abort();
        if (__builtin_add_overflow(a, y[j+3], &a)) abort();
        x += a;
    }
    uint64_t sum = 0;
    for (int i = 0; i < 4; i++) sum = sum * 31 + ((x >> (8*i)) & 255);
    printf("%lu\n", (unsigned long)sum);
}
