#include <stdint.h>

unsigned run(unsigned n) {
    uint64_t x = 1;
    unsigned sum = 0;
    for (unsigned i = 1; i <= n; ++i) {
        x = (x ^ (x >> 7)) * 0x2545f4914f6cdd1dULL + i;
        sum += (unsigned)(x / (i | 1)) ^ (unsigned)(x >> (i & 63));
        sum = __builtin_rotateleft32(sum, i);
    }
    return sum;
}
