#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = 256, *xs = malloc(512 * 8);
    for (uint64_t i = 0; i < 256; ++i) xs[i] = i * 7;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t at = i & 127, off = (i * 3) & 63;
        memmove(xs + at + 1, xs + at, (len - at) * 8); xs[at] = i; ++len;
        uint64_t gone = xs[off];
        memmove(xs + off, xs + off + 1, (len - off - 1) * 8); --len;
        xs[200] += gone;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; ++i) for (int j = 0; j < 8; ++j) sum = sum * 31 + ((xs[i] >> (j * 8)) & 255);
    printf("%lu\n", (unsigned long)sum);
}
