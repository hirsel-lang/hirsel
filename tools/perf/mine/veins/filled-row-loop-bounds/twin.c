#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), hash = 1;
    const uint64_t blocks = 64;
    uint64_t row[blocks];
    for (uint64_t b = 0; b < blocks; ++b) row[b] = UINT64_MAX;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t carry = (hash ^ i) & 1;
        for (uint64_t b = 0; b < blocks; ++b) {
            uint64_t word = row[b];
            row[b] = (word << 1) | carry;
            carry = word >> 63;
        }
        hash = hash * 31 + carry;
    }
    for (uint64_t b = 0; b < blocks; ++b)
        for (uint64_t j = 0; j < 8; ++j)
            hash = hash * 31 + ((row[b] >> (j * 8)) & 255);
    printf("%llu\n", (unsigned long long)hash);
    return 0;
}
