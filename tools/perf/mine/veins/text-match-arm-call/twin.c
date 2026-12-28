#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct text { const char *at; uint64_t len; };
#define IS(s) (w.len == sizeof(s) - 1 && !memcmp(w.at, s, sizeof(s) - 1))
static __attribute__((noinline)) uint64_t code(struct text w) {
    if (IS("length")) return 2;
    if (IS("select")) return 3;
    if (IS("to_entries")) return 5;
    if (IS("add")) return 7;
    if (IS("any")) return 11;
    if (IS("flatten")) return 13;
    if (IS("reverse")) return 17;
    if (IS("startswith")) return 19;
    if (IS("map")) return 23;
    if (IS("floor")) return 29;
    return 31;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    const struct text words[] = {{"map", 3}, {"floor", 5}, {"keys", 4}, {"ltrimstr", 8}};
    for (uint64_t i = 0; i < n; ++i)
        sum = sum * 31 + code(words[i & 3]);
    printf("%lu\n", sum);
}
