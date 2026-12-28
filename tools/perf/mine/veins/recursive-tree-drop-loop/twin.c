#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct Val { uint64_t t; union { uint64_t n; struct { struct Val *p; size_t len; } s; }; } Val;
static Val make(uint64_t seed) {
    Val *top = malloc(4 * sizeof(Val));
    for (uint64_t a = 0; a < 4; a++) {
        Val *row = malloc(256 * sizeof(Val));
        for (uint64_t b = 0; b < 256; b++) row[b] = (Val){0, {.n = seed ^ (a * 257 + b)}};
        top[a] = (Val){1, {.s = {row, 256}}};
    }
    return (Val){1, {.s = {top, 4}}};
}
static void drop_val(Val *v) {
    if (v->t == 1) {
        for (size_t i = 0; i < v->s.len; i++) drop_val(&v->s.p[i]);
        free(v->s.p);
    }
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        Val t = make(i + 1);
        sum = sum * 31 + (t.s.p[i & 3].s.p[i & 255].n & 255);
        drop_val(&t);
    }
    printf("%llu\n", (unsigned long long)sum);
}
