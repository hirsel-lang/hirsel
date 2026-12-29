#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t v[12]; } Span;
__attribute__((noinline)) static Span build(uint64_t x, uint64_t y) {
    if (x == 0) return build(1, y);
    return (Span){{x, x ^ 1, x ^ 2, y, y ^ 3, y ^ 4, x ^ y, x + y, x ^ 5, y ^ 6, x ^ 7, y ^ 8}};
}
static inline Span choose(uint64_t sel, uint64_t x, uint64_t y) {
    if ((sel & 1) == 0) return build(x, y);
    return build(y, x);
}
__attribute__((noinline)) static uint64_t sink(const Span *s, uint64_t bias) {
    if (bias == 0) return sink(s, 1);
    return (s->v[0] ^ s->v[1] ^ s->v[2] ^ s->v[3] ^ s->v[4] ^ s->v[5] ^ s->v[6] ^ s->v[7] ^ bias)
        + (s->v[8] ^ s->v[9] ^ s->v[10] ^ s->v[11]);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 1;
    for (uint64_t i = 1; i <= n; ++i) {
        Span s = choose(i, acc | 1, i ^ 0x55);
        acc = acc * 31 + sink(&s, i + 7);
    }
    printf("%llu\n", (unsigned long long)acc);
}
