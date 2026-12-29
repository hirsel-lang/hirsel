#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t v[4]; } Span;
typedef struct { uint64_t tag; Span ok; } Res;

__attribute__((noinline)) static void adjust(Span *x, uint64_t k) {
    if (k == 0) adjust(x, 1);
    x->v[2] += k & 3;
    x->v[3] += k & 7;
}
__attribute__((noinline)) static Res make_span(uint64_t seed) {
    if (seed == 0) return make_span(1);
    Res r = {0, {{seed & 1, seed ^ 7, (seed & 15) + 1, (seed & 31) + 4}}};
    if (seed & 16) adjust(&r.ok, seed);
    r.ok.v[2] += seed & 1;
    return r;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 1;
    for (uint64_t i = 1; i <= n; i++) {
        Res r = make_span(i | 32);
        if (r.tag) return 2;
        acc = acc * 31 + (r.ok.v[0] + r.ok.v[1] + r.ok.v[2] * 3 + r.ok.v[3] * 5);
    }
    printf("%llu\n", (unsigned long long)acc);
}
