#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), budget = UINT64_MAX;
    _Alignas(64) uint8_t row[128];
    for (unsigned i = 0; i < 128; i++) row[i] = i;
    for (uint64_t i = 0; i < n; i++) {
        size_t start = (i & 1) * 64, width = 32 + (i & 31);
        row[start] += (uint8_t)i;
        // One step for the loop, one for the call and one per started page.
        uint64_t cost = 1 + 1 + ((width + 4095) >> 12);
        if (budget <= cost) abort();
        budget -= cost;
        memmove(row + 64 - start, row + start, width);
    }
    uint64_t sum = 0;
    for (unsigned i = 0; i < 128; i++) sum = sum * 31 + row[i];
    printf("%llu\n", (unsigned long long)sum);
}
