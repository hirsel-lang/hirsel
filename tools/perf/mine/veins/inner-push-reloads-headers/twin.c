#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
struct vec { uint32_t *data; uint64_t len, cap; };
struct lists { struct vec *rare, a, b; };
__attribute__((noinline)) static void push(struct vec *v, uint32_t x) {
    if (v->len == v->cap) v->data = realloc(v->data, (v->cap = v->cap * 2 + 4) * 4);
    v->data[v->len++] = x;
}
__attribute__((noinline)) static uint32_t run(struct lists *s, uint64_t n) {
    const struct vec a = s->a, b = s->b;
    uint32_t x = 0;
    for (uint64_t i = 0; i < n; i++) {
        if ((x & 7) >= a.len) abort();
        uint32_t j = a.data[x & 7] & 7;
        if (j >= b.len) abort();
        x = b.data[j] ^ (uint32_t)i;
        if (x == 77) push(&s->rare[0], x);
    }
    return x;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint32_t p[] = {3, 1, 4, 1, 5, 9, 2, 6}, q[] = {2, 7, 1, 8, 2, 8, 1, 8};
    struct lists s = {calloc(1, sizeof(struct vec)), {p, 8, 8}, {q, 8, 8}};
    printf("%u\n", run(&s, strtoull(argv[1], 0, 10)));
}
