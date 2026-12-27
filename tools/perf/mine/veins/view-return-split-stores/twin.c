#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t error, len; uint8_t *at; } Got;

__attribute__((noipa)) static Got next(uint8_t *s, uint64_t len, uint64_t at, uint64_t size) {
    if (at + size > len) return (Got){size, 0, 0};
    for (uint64_t i = at; i < at + 2; i++) s[i < len ? i : (abort(), 0)] += (uint8_t)size;
    return (Got){0, size, s + at};
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *s = malloc(1024);
    memset(s, 7, 1024);
    for (uint64_t i = 0; i < n; i++) {
        Got got = next(s, 1024, i & 511, 8 + (sum & 63));
        if (got.error) return 3;
        if (!got.len) abort();
        sum = sum * 31 + got.at[got.len - 1];
    }
    Got last = next(s, 1024, 0, 1024);
    if (last.error) return 3;
    for (uint64_t i = 0; i < last.len; i++) sum = sum * 31 + last.at[i];
    printf("%llu\n", (unsigned long long)sum);
}
