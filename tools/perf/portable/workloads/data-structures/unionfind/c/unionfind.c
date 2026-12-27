#include "unionfind.h"

#include <stdlib.h>
#include <string.h>

#if defined(__GNUC__) || defined(__clang__)
#define UF_LIKELY(x)   __builtin_expect(!!(x), 1)
#define UF_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define UF_NOINLINE    __attribute__((noinline))
#else
#define UF_LIKELY(x)   (x)
#define UF_UNLIKELY(x) (x)
#define UF_NOINLINE
#endif

/*
 * Single flat int32_t array (flexible array member):
 *   - For a root r:     data[r] == -(int32_t)size(r) < 0
 *   - For a non-root x: data[x] == (int32_t)parent(x) >= 0
 *
 * Valid for all n < 2^31: element indices fit in [0, 2^31 - 1] and
 * negated set sizes fit in [-(2^31 - 1), -1] (never INT32_MIN).
 */
struct unionfind {
    uint32_t n;
    uint32_t sets;
    int32_t data[];
};

typedef struct {
    uint32_t root;
    int32_t neg_size;
} uf_root;

/*
 * Slow path for depth >= 2, performing full iterative path compression.
 * Preconditions:
 *   - x and r are non-roots and v is an element in the same tree
 *     (initially r = data[x], v = data[r]).
 *   - Union by size bounds tree depth to floor(log2(n)) <= 30 for n < 2^31,
 *     so the 32-element path buffer can never overflow.
 */
static UF_NOINLINE uf_root uf_find_slow(int32_t * restrict data,
                                        uint32_t x,
                                        uint32_t r,
                                        uint32_t v) {
    int32_t next = data[v];
    if (next < 0) {
        /* Depth 2: x -> r -> v (root). r already points to v. */
        data[x] = (int32_t)v;
        return (uf_root){ v, next };
    }

    uint32_t curr = (uint32_t)next;
    int32_t p = data[curr];
    if (p < 0) {
        /* Depth 3: x -> r -> v -> curr (root). v already points to curr. */
        data[x] = (int32_t)curr;
        data[r] = (int32_t)curr;
        return (uf_root){ curr, p };
    }

    /* Depth >= 4: walk to the root recording non-root nodes, then compress. */
    uint32_t path[32];
    path[0] = x;
    path[1] = r;
    path[2] = v;
    uint32_t len = 3;

    for (;;) {
        uint32_t prev = curr;
        curr = (uint32_t)p;
        p = data[curr];
        if (p < 0) {
            break;
        }
        path[len++] = prev;
    }

    for (uint32_t i = 0; i < len; i++) {
        data[path[i]] = (int32_t)curr;
    }
    return (uf_root){ curr, p };
}

unionfind *uf_new(uint32_t n) {
    size_t bytes = sizeof(struct unionfind) + (size_t)n * sizeof(int32_t);
    unionfind *uf = (unionfind *)malloc(bytes);
    if (!uf) {
        abort();
    }
    uf->n = n;
    uf->sets = n;
    if (n > 0) {
        /* All-ones bytes represent -1 in two's-complement int32_t. */
        memset(uf->data, 0xFF, (size_t)n * sizeof(int32_t));
    }
    return uf;
}

void uf_free(unionfind *uf) {
    free(uf);
}

uint32_t uf_find(unionfind *uf, uint32_t x) {
    int32_t * restrict data = uf->data;
    int32_t p = data[x];
    uint32_t r = (p < 0) ? x : (uint32_t)p;
    int32_t v = data[r];
    if (UF_LIKELY(v < 0)) {
        return r;
    }
    return uf_find_slow(data, x, r, (uint32_t)v).root;
}

bool uf_union(unionfind *uf, uint32_t a, uint32_t b) {
    int32_t * restrict data = uf->data;
    int32_t pa = data[a];
    int32_t pb = data[b];
    uint32_t ra = (pa < 0) ? a : (uint32_t)pa;
    uint32_t rb = (pb < 0) ? b : (uint32_t)pb;
    int32_t va = data[ra];
    int32_t vb = data[rb];

    if (UF_UNLIKELY((((uint32_t)va & (uint32_t)vb) & 0x80000000u) == 0)) {
        if (va >= 0) {
            uf_root res = uf_find_slow(data, a, ra, (uint32_t)va);
            ra = res.root;
            va = res.neg_size;
        }
        if (vb >= 0) {
            uf_root res = uf_find_slow(data, b, rb, (uint32_t)vb);
            rb = res.root;
            vb = res.neg_size;
        }
    }

    if (ra == rb) {
        return false;
    }

    /*
     * Union by size: negative sizes, so va > vb means size(ra) < size(rb).
     * On a tie (va == vb), keep ra as the root.
     */
    uint32_t keep = (va > vb) ? rb : ra;
    uint32_t hang = (va > vb) ? ra : rb;
    data[keep] = va + vb;
    data[hang] = (int32_t)keep;
    uf->sets--;
    return true;
}

bool uf_connected(unionfind *uf, uint32_t a, uint32_t b) {
    int32_t * restrict data = uf->data;
    int32_t pa = data[a];
    int32_t pb = data[b];
    uint32_t ra = (pa < 0) ? a : (uint32_t)pa;
    uint32_t rb = (pb < 0) ? b : (uint32_t)pb;
    int32_t va = data[ra];
    int32_t vb = data[rb];

    if (UF_UNLIKELY((((uint32_t)va & (uint32_t)vb) & 0x80000000u) == 0)) {
        if (va >= 0) {
            ra = uf_find_slow(data, a, ra, (uint32_t)va).root;
        }
        if (vb >= 0) {
            rb = uf_find_slow(data, b, rb, (uint32_t)vb).root;
        }
    }
    return ra == rb;
}

uint32_t uf_set_size(unionfind *uf, uint32_t x) {
    int32_t * restrict data = uf->data;
    int32_t p = data[x];
    uint32_t r = (p < 0) ? x : (uint32_t)p;
    int32_t v = data[r];
    if (UF_LIKELY(v < 0)) {
        return 0u - (uint32_t)v;
    }
    return 0u - (uint32_t)uf_find_slow(data, x, r, (uint32_t)v).neg_size;
}

uint32_t uf_sets(const unionfind *uf) {
    return uf->sets;
}

uint32_t uf_len(const unionfind *uf) {
    return uf->n;
}

uint32_t uf_parent(const unionfind *uf, uint32_t x) {
    int32_t p = uf->data[x];
    return p < 0 ? x : (uint32_t)p;
}
