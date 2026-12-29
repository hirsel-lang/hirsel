#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), hash = 17, sum = 0;
    const char *text = "17999999701800000030123456789009876543210";
    for (uint64_t i = 0; i < n; ++i) {
        const char *ten = text + ((hash ^ i) & 31);
        uint64_t value = 0;
        for (int j = 0; j < 10; ++j) {
            uint64_t d = (unsigned char)ten[j] - (uint64_t)'0';
            if (d >= 10) abort();
            value = value * 10 + d;
        }
        hash = hash * 31 + value;
    }
    for (int i = 0; i < 8; ++i) sum = sum * 31 + ((hash >> (8 * i)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
