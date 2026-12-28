#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { int bad; uint64_t a, b; } Outcome;
static inline Outcome parse(const uint8_t buf[1024], uint64_t at) {
    uint64_t b0 = buf[at];
    if (b0 >= 128) return (Outcome){1, at, b0};
    if (b0 > 4) return (Outcome){1, at + 1, b0};
    return (Outcome){0, b0, buf[at + 1]};
}
static inline uint64_t rotl(uint64_t x, unsigned k) { return (x << k) | (x >> (64 - k)); }
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), d = 0;
    uint8_t buf[1024], tags[3] = {140, 20, 2};
    for (int i = 0; i < 1024; i++) buf[i] = 3;
    for (uint64_t i = 0; i < 256; i++) {
        buf[i * 4] = tags[i % 3];
        buf[i * 4 + 1] = (uint8_t)(i * 17 + 5);
    }
    for (uint64_t i = 0; i < n; i++) {
        Outcome o = parse(buf, (i & 255) * 4);
        d = o.bad ? rotl(d, 11) + ((o.a << 16) ^ o.b) : rotl(d, 7) + (o.a ^ (o.b << 8));
    }
    printf("%llu\n", (unsigned long long)d);
    return 0;
}
