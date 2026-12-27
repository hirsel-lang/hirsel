#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct tables { uint64_t first, a[256], b[256]; };

__attribute__((noinline)) static uint64_t run(const struct tables *t, uint64_t n) {
    const uint64_t *a = t->a, *b = t->b;
    uint64_t x = 1;
    for (uint64_t i = 0; i < n; i++) {
        x = ((x + a[(x ^ i) & 255]) >> 7) + b[x & 255];
        if ((x & 0xfff) == 0) x = a[(x >> 12) & 255] ^ b[(x >> 20) & 255];
    }
    return x;
}

int main(int argc, char **argv) {
    static struct tables t;
    t.first = 1;
    for (uint64_t i = 0; i < 256; i++) {
        t.a[i] = (i + 1) * 0x9e3779b97f4a7c15;
        t.b[i] = (i + 3) * 0xbf58476d1ce4e5b9;
    }
    printf("%llu\n", (unsigned long long)run(&t, strtoull(argv[1], 0, 10)));
}
