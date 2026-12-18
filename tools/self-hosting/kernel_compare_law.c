// Link this SEM-7 consumer with the private kernel_leaf output and
// -fno-builtin-memcmp -Wl,--wrap=memcmp. The oracle compares unsigned
// bytes itself. The wrapper checks both read extents and C int narrowing.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int8_t hirsel_core_compare_bytes(const uint8_t *, uint64_t, const uint8_t *, uint64_t);
extern int __real_memcmp(const void *, const void *, size_t);
static size_t expect_len;
static unsigned calls;

int __wrap_memcmp(const void *a, const void *b, size_t n) {
#if defined(__x86_64__)
    // The return address and saved frame pointer consume one 16-byte pair.
    if ((uintptr_t)__builtin_frame_address(0) % 16) abort();
#endif
    if (!a || !b || !n || n != expect_len || ++calls != 1) abort();
    int r = __real_memcmp(a, b, n);
    return r < 0 ? INT32_MIN : r > 0 ? INT32_MAX : 0;
}

static void check(const uint8_t *a, size_t n, const uint8_t *b, size_t m) {
    calls = 0;
    expect_len = n < m ? n : m;
    int expected = (n > m) - (n < m);
    for (size_t i = 0; i < expect_len; i++) {
        if (a[i] != b[i]) {
            expected = (a[i] > b[i]) - (a[i] < b[i]);
            break;
        }
    }
    int got = hirsel_core_compare_bytes(a, n, b, m);
    if (got != expected || calls != (expect_len != 0)) abort();
}

int main(void) {
    uint8_t a[33], b[33];
    for (size_t k = 0; k < sizeof a; k++) a[k] = (uint8_t)(113 * k);
    unsigned cases = 0;
    for (size_t i = 0; i <= sizeof a; i++) {
        memcpy(b, a, sizeof a);
        if (i < sizeof b) b[i] ^= 0xff;
        for (size_t n = 0; n <= sizeof a; n++) {
            for (size_t m = 0; m <= sizeof b; m++) {
                check(n ? a : NULL, n, m ? b : NULL, m);
                check(m ? b : NULL, m, n ? a : NULL, n);
                cases += 2;
            }
        }
    }
    printf("%u SEM-7 cases passed\n", cases);
    return 0;
}
