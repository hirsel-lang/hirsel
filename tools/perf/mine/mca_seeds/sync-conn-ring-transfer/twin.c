#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t k;
    uint64_t v;
} Msg;

typedef struct {
    Msg buf[64];
    _Atomic uint64_t head;
    _Atomic uint64_t tail;
} Ring;

__attribute__((noinline))
static uint64_t kernel(Ring *r, uint64_t n) {
    uint64_t x = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t t = atomic_load_explicit(&r->tail, memory_order_relaxed);
        r->buf[t & 63u] = (Msg){ x, i };
        atomic_store_explicit(&r->tail, t + 1, memory_order_release);
        uint64_t h = atomic_load_explicit(&r->head, memory_order_relaxed);
        if (h == atomic_load_explicit(&r->tail, memory_order_acquire)) {
            abort();
        }
        Msg m = r->buf[h & 63u];
        atomic_store_explicit(&r->head, h + 1, memory_order_release);
        x = m.k * 31ULL + m.v;
    }
    return x;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Ring r;
    atomic_init(&r.head, 0);
    atomic_init(&r.tail, 0);
    printf("%llu\n", (unsigned long long)kernel(&r, n));
    return 0;
}
