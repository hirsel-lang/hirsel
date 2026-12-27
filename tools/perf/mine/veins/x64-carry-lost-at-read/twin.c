#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <x86intrin.h>

static uint64_t add(const uint64_t *a, uint64_t an, const uint64_t *b, uint64_t bn, uint64_t i, uint64_t *word) {
    unsigned long long s0, s1, s2, s3;
    if (i + 4 > an || i + 4 > bn) abort();
    unsigned char c = _addcarry_u64(0, a[i], b[i], &s0);
    c = _addcarry_u64(c, a[i + 1], b[i + 1], &s1);
    c = _addcarry_u64(c, a[i + 2], b[i + 2], &s2);
    c = _addcarry_u64(c, a[i + 3], b[i + 3], &s3);
    *word = s0 ^ s1 ^ s2 ^ s3;
    return c;
}

int main(int argc, char **argv) {
    static uint64_t a[67], b[67];
    uint64_t sum = 0, word, len = argc + 65;
    for (uint64_t i = 0; i < 67; i++) a[i] = (i + 1) * 0x9e3779b97f4a7c15, b[i] = ~a[i] + (i & 1);
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        uint64_t carry = add(a, len, b, len, i & 63, &word);
        b[i & 63] = b[i & 63] * 31 + (word ^ carry);
    }
    for (int i = 0; i < 536; i++) sum = sum * 31 + (b[i / 8] >> i % 8 * 8 & 255);
    printf("%llu\n", (unsigned long long)sum);
}
