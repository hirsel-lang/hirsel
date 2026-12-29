#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t rotl64(uint64_t x, unsigned r) { return (x << r) | (x >> (64 - r)); }
static uint64_t load64(const uint8_t *p) { uint64_t w; memcpy(&w, p, 8); return w; }
static uint64_t round64(uint64_t acc, uint64_t lane) {
    return rotl64(acc + lane * 0xc2b2ae3d27d4eb4full, 31) * 0x9e3779b185ebca87ull;
}

static uint64_t stripe(const uint8_t *data, size_t n, uint64_t seed) {
    uint64_t v1 = seed ^ 0x9e3779b185ebca87ull, v2 = seed ^ 0xc2b2ae3d27d4eb4full;
    uint64_t v3 = seed, v4 = seed - 0x9e3779b185ebca87ull;
    for (size_t at = 0; at + 32 <= n; at += 32) {
        v1 = round64(v1, load64(data + at));
        v2 = round64(v2, load64(data + at + 8));
        v3 = round64(v3, load64(data + at + 16));
        v4 = round64(v4, load64(data + at + 24));
    }
    return (rotl64(v1, 1) ^ rotl64(v2, 7)) + (rotl64(v3, 12) ^ rotl64(v4, 18));
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 1;
    uint8_t data[4096];
    for (size_t i = 0; i < 4096; i++) data[i] = (uint8_t)(i * 37 + 13);
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + stripe(data, sizeof(data), sum ^ i);
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
