#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t digits(uint64_t value) {
    uint64_t x = value, out = 0;
    while (x != 0) {
        uint64_t q = x / 10, r = x - q * 10;
        out = out * 10 + r;
        x = q;
    }
    return out;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < n; ++i) sum += digits(i ^ UINT64_C(0x9e3779b97f4a7c15));
    printf("%" PRIu64 "\n", sum);
}
