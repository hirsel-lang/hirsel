#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t *p; size_t len, cap; } Vec;
static uint64_t walk(const uint8_t *buf, size_t n, int rec, Vec *out) {
    uint64_t sum = 0;
    for (size_t at = 0; at < n; at++) {
        uint64_t v = buf[at];
        sum = sum * 31u + v;
        if (rec) {
            if (out->len == out->cap) {
                out->cap = out->cap ? out->cap * 2 : 8;
                out->p = realloc(out->p, out->cap * sizeof(uint64_t));
            }
            out->p[out->len++] = v;
        }
    }
    return sum;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), acc = 0;
    uint8_t buf[8] = {1, 3, 7, 13, 29, 53, 97, 193};
    for (uint64_t i = 0; i < n; i++) {
        buf[i & 7] = (uint8_t)(acc + i);
        Vec s = {0, 0, 0};
        acc = acc * 31u + walk(buf, 8, acc == UINT64_MAX, &s);
        if (s.p) free(s.p);
    }
    return printf("%llu\n", (unsigned long long)acc) < 0;
}
