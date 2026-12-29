#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t rc;
    uint64_t val;
} Node;

static inline Node *rc_share(Node *p) {
    p->rc++;
    return p;
}

static inline void rc_drop(Node *p) {
    if (--p->rc == 0) {
        free(p);
    }
}

__attribute__((noinline))
static uint64_t kernel(Node *a, Node *b, uint64_t n) {
    Node *cur = rc_share(a);
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        Node *next = ((acc & 1ULL) == 0ULL) ? rc_share(a) : rc_share(b);
        acc = acc * 6364136223846793005ULL + (cur->val ^ i);
        rc_drop(cur);
        cur = next;
    }
    uint64_t out = acc + cur->val;
    rc_drop(cur);
    return out;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Node *a = malloc(sizeof(Node));
    Node *b = malloc(sizeof(Node));
    a->rc = 1; a->val = 0x9e3779b97f4a7c15ULL;
    b->rc = 1; b->val = 0xbf58476d1ce4e5b9ULL;
    uint64_t ans = kernel(a, b, n);
    rc_drop(a);
    rc_drop(b);
    printf("%llu\n", (unsigned long long)ans);
    return 0;
}
