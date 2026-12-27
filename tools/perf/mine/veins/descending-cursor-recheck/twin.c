#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 1, sum = 0;
    static uint64_t table[1089];
    const uint64_t starts[4] = {1056, 1071, 1064, 1088};
    for (int i = 0; i < 1089; i++) {
        x = x * 0x5851F42D4C957F2D + 0x14057B7EF767814F;
        table[i] = x;
    }
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = starts[i & 3];
        for (int k = 0; k < 31; k++) {
            const uint64_t step = 33;
            if (at < step) abort();
            at -= step;
            if (at >= 1089) abort();
            sum = (sum << 5 | sum >> 59) ^ table[at];
        }
    }
    printf("%lu\n", (unsigned long)sum);
}
