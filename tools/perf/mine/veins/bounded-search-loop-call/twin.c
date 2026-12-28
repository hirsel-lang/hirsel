#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t slot_of(const uint64_t *keys, uint64_t key) {
    uint64_t at = (key >> 32) % 64;
    for (uint64_t i = 0; i < 64; i++) {
        if (keys[at] == key || keys[at] == 0) return at;
        at = (at + 1) % 64;
    }
    return 0;
}

int main(int argc, char **argv) {
    uint64_t n = argc > 1 ? strtoull(argv[1], 0, 10) : 0, x = 1;
    uint64_t *keys = calloc(64, sizeof *keys);
    if (!keys) return 1;
    for (uint64_t s = 0; s < 64; s++) keys[(s + 8) % 64] = s << 32 | (s + 1);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t s = i * 7 % 64;
        x = x * 31 + slot_of(keys, s << 32 | (s + 1));
    }
    printf("%llu\n", (unsigned long long)x);
    free(keys);
    return 0;
}
