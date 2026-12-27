#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define ROTL(x, k) ((x) << (k) | (x) >> (64 - (k)))
struct vec { uint64_t *data, len, cap; };
__attribute__((noinline)) static void push(struct vec *v, uint64_t x) {
    if (v->len == v->cap) v->data = realloc(v->data, (v->cap = v->cap * 2 + 4) * 8);
    v->data[v->len++] = x;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    struct vec rare = {0, 0, 0};
    uint64_t n = strtoull(argv[1], 0, 10), a = n, b = 2, c = 3, d = 4;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t p = ROTL(a ^ i, 7), q = ROTL(b ^ p, 9), r = ROTL(c ^ q, 13);
        a = (b ^ c ^ r) + (p & q);
        b = (c ^ d ^ p) + (q & r);
        c = (d ^ a ^ q) + (r & p);
        d = ROTL(a ^ b ^ d ^ r, 18);
        if (d == 77) push(&rare, d);
    }
    printf("%lu\n", d);
}
