#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static uint64_t run(const uint8_t *xs, uint64_t len, uint64_t n) {
    if (len < 8) return 0;
    uint64_t cap = len - 8, at = 0, x = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w;
        if (at > len - 8) abort();
        memcpy(&w, xs + at, 8);
        x = x * 31 + w;
        uint64_t next = at + 1 + (x & 15);
        at = next > cap ? 0 : next;
    }
    return x;
}

int main(int argc, char **argv) {
    uint8_t *xs = malloc(4096);
    for (int i = 0; i < 4096; i++) xs[i] = i * 7;
    printf("%llu\n", (unsigned long long)run(xs, 4096, strtoull(argv[1], 0, 10)));
}
