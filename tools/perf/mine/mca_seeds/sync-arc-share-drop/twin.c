#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    _Atomic uint64_t rc;
    uint64_t val;
} Node;

static inline Node *arc_share(Node *p) {
    atomic_fetch_add_explicit(&p->rc, 1, memory_order_relaxed);
    return p;
}

static inline void arc_drop(Node *p) {
    if (atomic_fetch_sub_explicit(&p->rc, 1, memory_order_acq_rel) == 1) {
        free(p);
    }
}

__attribute__((noinline))
static uint64_t kernel(Node *a, Node *b, uint64_t n) {
    Node *cur = arc_share(a);
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        Node *next = ((acc & 1ULL) == 0ULL) ? arc_share(a) : arc_share(b);
        acc = acc * 6364136223846793005ULL + (cur->val ^ i);
        arc_drop(cur);
        cur = next;
    }
    uint64_t out = acc + cur->val;
    arc_drop(cur);
    return out;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Node *a = malloc(sizeof(Node));
    Node *b = malloc(sizeof(Node));
    atomic_init(&a->rc, 1); a->val = 0x9e3779b97f4a7c15ULL;
    atomic_init(&b->rc, 1); b->val = 0xbf58476d1ce4e5b9ULL;
    uint64_t ans = kernel(a, b, n);
    arc_drop(a);
    arc_drop(b);
    printf("%llu\n", (unsigned long long)ans);
    return 0;
}
