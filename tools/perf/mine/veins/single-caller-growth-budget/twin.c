#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint32_t mix(const uint32_t *t, uint32_t y) {
    y = ((y ^ y >> 15) * 0x9e3779b1u) ^ t[y & 255];
    y = ((y ^ y >> 14) * 0x85ebca6bu) ^ t[y & 255];
    y = ((y ^ y >> 13) * 0xc2b2ae35u) ^ t[y & 255];
    y = ((y ^ y >> 12) * 0x27d4eb2fu) ^ t[y & 255];
    return ((y ^ y >> 11) * 0x165667b1u) ^ t[y & 255];
}
static uint32_t enter(uint32_t *t, uint32_t x, uint32_t y) {
    uint32_t slot = x * 0x9e3779b1u >> 24, held = t[slot];
    t[slot] = y;
    t[y & 255] = held ^ x;
    return held + y;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint32_t t[256], x = 7;
    for (int i = 0; i < 256; i++) t[i] = 1;
    for (uint64_t n = strtoull(argv[1], 0, 10); n > 0; n--)
        x = enter(t, x, mix(t, mix(t, mix(t, mix(t, mix(t, x))))));
    printf("%u %u\n", x, t[x & 255]);
}
