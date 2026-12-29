#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t key, val, used; } Slot;
static uint64_t key(uint64_t i) { return i * 0x9e3779b97f4a7c15ULL >> 20; }
static uint64_t home(uint64_t k) { __uint128_t m = (__uint128_t)(k ^ 0x243f6a8885a308d3ULL) * 0xe7037ed1a0b529dbULL; return (uint64_t)(m ^ (m >> 64)) & 511; }
static uint64_t find(const Slot *t, uint64_t k) {
    uint64_t s = home(k);
    while (t[s].used && t[s].key != k) s = (s + 1) & 511;
    return s;
}
static void put(Slot *t, uint64_t k, uint64_t v) { t[find(t, k)] = (Slot){ k, v, 1 }; }
static void drop(Slot *t, uint64_t hole) {
    for (uint64_t s = (hole + 1) & 511; t[s].used; s = (s + 1) & 511)
        if (((s - home(t[s].key)) & 511) >= ((s - hole) & 511)) { t[hole] = t[s]; hole = s; }
    t[hole].used = 0;
}
int main(int argc, char **argv) {
    (void)argc; uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    Slot *t = calloc(512, sizeof(Slot));
    for (uint64_t i = 0; i < 256; i++) put(t, key(i), i);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t s = find(t, key(i));
        if (t[s].used) { sum = sum * 31 + t[s].val; drop(t, s); }
        put(t, key(i + 256), sum ^ i);
        s = find(t, key(i + 1 + (sum & 255))); if (t[s].used) sum = sum * 31 + t[s].val;
    }
    for (uint64_t i = n; i < n + 256; i++) sum = sum * 31 + t[find(t, key(i))].val;
    printf("%llu\n", (unsigned long long)sum);
}
