#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t *p, len, cap; } list;

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    list *key = malloc(sizeof *key);
    *key = (list){malloc(32 * 8), 16, 32};
    for (uint64_t i = 0; i < 16; i++) key->p[i] = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = i & 15;
        if (key->cap - key->len < at + 1) {
            key->cap = 2 * (key->len + at + 1);
            key->p = realloc(key->p, key->cap * 8);
        }
        key->p[at] = key->p[at] * 31 + i;
    }
    for (uint64_t i = 0; i < key->len; i++) sum = sum * 31 + key->p[i];
    printf("%llu\n", (unsigned long long)sum);
}
