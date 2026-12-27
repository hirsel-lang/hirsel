#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
struct key { uint8_t kind, n; uint8_t b[30]; const uint8_t *p; uint64_t len; };
struct view { const uint8_t *p; uint64_t n; };
static struct view text(const struct key *k) {
    return k->kind == 0 ? (struct view){k->b, k->n} : (struct view){k->p, k->len};
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    struct key *keys = calloc(16, sizeof *keys);
    for (int i = 0; i < 16; i++) {
        keys[i].n = i + 1;
        for (int j = 0; j < 30; j++) keys[i].b[j] = i * 3;
    }
    for (uint64_t i = 0; i < n; i++) {
        struct view t = text(&keys[(sum ^ i) & 15]);
        if (t.n == 0) abort();
        sum = sum * 31 + t.p[t.n - 1];
    }
    printf("%llu\n", (unsigned long long)sum);
}
