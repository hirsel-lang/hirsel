#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), vals[64], sum = 0;
    uint8_t digits[64] = {0};
    for (uint64_t i = 0; i < 64; i++) vals[i] = (i + 1) * 0x123456789abcdef1ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t cur = vals[i & 63] + i;
        uint64_t q = cur / 10ULL;
        uint64_t ten_q = 10ULL * q;
        if (ten_q > cur) abort();
        uint64_t rem = cur - ten_q;
        if (rem > 255ULL) abort();
        digits[i & 63] = (uint8_t)(digits[i & 63] + (uint8_t)rem);
    }
    for (int i = 0; i < 64; i++) sum = sum * 31ULL + digits[i];
    printf("%llu\n", (unsigned long long)sum);
}
