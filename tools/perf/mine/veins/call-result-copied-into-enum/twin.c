#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t tag, w[4]; } Kind;
typedef struct { uint64_t tag; Kind kind; } Event;

__attribute__((noinline)) static Kind kind_of(uint64_t i) {
    if ((i & 7) == 0) i ^= 1;
    if ((i & 7) == 1) return (Kind){0, {i}};
    return (Kind){1, {i, i ^ 5, i ^ 10, i ^ 9}};
}

__attribute__((noinline)) static uint64_t hash(uint64_t sum, const Event *e) {
    const uint64_t *w = e->kind.w;
    if (e->kind.tag == 0) return sum * 31 ^ w[0] ^ (e->tag == 0);
    if (e->tag == 0) return (sum ^ w[0] ^ w[1]) * 31 ^ w[2] * 7 ^ w[3];
    return (sum ^ w[1] ^ w[2]) * 31 ^ w[3] * 7 ^ w[0];
}

int main(int argc, char **argv) {
    uint64_t n = argc == 2 ? strtoull(argv[1], 0, 10) : 0, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        Event start = {0, kind_of(i)};
        sum = hash(sum, &start);
        Event end = {1, kind_of(i ^ 3)};
        sum = hash(sum, &end);
    }
    printf("%llu\n", (unsigned long long)sum);
}
