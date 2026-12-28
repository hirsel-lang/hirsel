// Workloads: hirsel-search. Native checks a stored list's length once, then copies and tests its numbers.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
__attribute__((noinline)) static uint64_t *read_list(const uint8_t *b, uint64_t len, uint32_t *n) {
    memcpy(n, b, 4);
    if ((len - 4) / 8 != *n) return 0;
    uint64_t *xs = malloc(*n * 8ul), bad = 0;
    for (uint64_t i = 0; i < *n; i++) {
        memcpy(&xs[i], b + 4 + i * 8, 8);
        bad |= (xs[i] << 1 > 0xffe0000000000000) & (xs[i] != 0x7ff8000000000000);
    }
    return bad ? free(xs), NULL : xs;
}

int main(int argc, char **argv) {
    static uint8_t buf[516] = {64};
    for (int i = 0; i < 64; i++) memcpy(buf + 4 + i * 8, &(double){i}, 8);
    uint64_t n = strtoull(argv[1], 0, 10), s = 1;
    uint32_t len;
    for (uint64_t i = 0; i < n; i++) {
        buf[4 + i % 64 * 8] = s >> 40;
        uint64_t *ys = read_list(buf, 516, &len);
        s = s * 30 + (ys[s >> 58] ^ i ^ len);
        free(ys);
    }
    printf("%lu\n", s);
}
