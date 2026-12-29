#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noipa)) static uint64_t compare_windows(
    const uint8_t *xs, size_t n, size_t a1, size_t b1, size_t a2, size_t b2
) {
    if (a1 > b1 || b1 > n || a2 > b2 || b2 > n) abort();
    const uint8_t *one = xs + a1, *two = xs + a2;
    return (b1 - a1 > 0 && b2 - a2 > 0) ? (uint64_t)(one[0] ^ two[0]) : 0;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), acc = 0;
    uint8_t buf[256];
    for (size_t i = 0; i < 256; i++) buf[i] = (uint8_t)(i * 37 + 11);
    for (uint64_t i = 0; i < n; i++) {
        size_t a1 = (size_t)((i ^ acc) & 63);
        size_t a2 = (size_t)(((i >> 3) ^ acc) & 63);
        size_t len = 16 + (size_t)((i >> 6) & 63);
        acc = acc * 31 + compare_windows(buf, 256, a1, a1 + len, a2, a2 + len);
    }
    printf("%lu\n", (unsigned long)acc);
}
