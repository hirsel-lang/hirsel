#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), a = 3, b = 5, c = 7, d = 11;
    for (uint64_t i = 0; i < n; ++i) {
        unsigned __int128 x = (unsigned __int128)b << 64 | a;
        unsigned __int128 y = (unsigned __int128)(d * c) << 64 | c;
        uint64_t lo = (uint64_t)(x + y), hi = (uint64_t)((x + y) >> 64);
        a = d;
        b = c;
        c = hi;
        d = lo;
    }
    uint64_t words[] = {a, b, c, d}, sum = 0;
    for (unsigned i = 0; i < 4; ++i)
        for (unsigned j = 0; j < 8; ++j)
            sum = sum * 31 + ((words[i] >> (8 * j)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
