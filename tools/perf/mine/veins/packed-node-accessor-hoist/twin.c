#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t flags, size; } Node;
typedef struct { Node *p; uint64_t n; } List;
static const Node *at(const List *v, uint64_t i) { if (i >= v->n) abort(); return v->p + i; }
static uint64_t flags(const List *v, uint64_t t) { return t & 1 ? t & 126 : at(v, t >> 1)->flags; }
static uint64_t size(const List *v, uint64_t t) { return t & 1 ? t >> 56 : at(v, t >> 1)->size; }

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 0;
    List *v = malloc(sizeof *v);
    *v = (List){malloc(64 * sizeof(Node)), 64};
    for (uint64_t i = 0; i < 64; i++) v->p[i] = (Node){i * 7, i ^ 5};
    for (uint64_t i = 0; i < n; i++) {
        uint64_t t = (i & 1) * 0x0500000000000000 | (i & 127);
        x = (x ^ size(v, t)) * 31 + flags(v, t);
    }
    printf("%lu\n", x);
}
