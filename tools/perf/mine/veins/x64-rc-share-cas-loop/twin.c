#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t rc; uint64_t val; } Cell;
static inline Cell *rc_share(Cell *p) {
    if (__atomic_fetch_add(&p->rc, 1, __ATOMIC_RELAXED) == UINT64_MAX) abort();
    return p;
}
static inline void rc_drop(Cell *p) {
    if (__atomic_sub_fetch(&p->rc, 1, __ATOMIC_ACQ_REL) == 0) free(p);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 1;
    Cell *a = malloc(sizeof(Cell)), *b = malloc(sizeof(Cell));
    *a = (Cell){1, 0x9e3779b97f4a7c15ULL}; *b = (Cell){1, 0xbf58476d1ce4e5b9ULL};
    Cell *cur = rc_share(a);
    for (uint64_t i = 0; i < n; i++) {
        Cell *next = (acc & 1) == 0 ? rc_share(a) : rc_share(b);
        acc = acc * 6364136223846793005ULL + (cur->val ^ i);
        rc_drop(cur); cur = next;
    }
    acc += cur->val;
    rc_drop(cur); rc_drop(a); rc_drop(b);
    printf("%llu\n", (unsigned long long)acc);
}
