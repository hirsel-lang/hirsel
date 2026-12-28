#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t walk(const uint64_t *links, uint64_t size, uint64_t n) {
    uint64_t at = 7;
    for (uint64_t i = 0; i < n; i++) {
        if (at > at + 4 || at + 4 > size) abort();
        const uint64_t *row = links + at;
        at = row[i & 3];
    }
    return at;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), *links = malloc(1027 * 8);
    for (uint64_t i = 0; i < 1027; i++) links[i] = (i * 389 + 71) & 1023;
    printf("%llu %llu\n", (unsigned long long)walk(links, 1027, n), (unsigned long long)walk(links, 1027, n + 1));
}
