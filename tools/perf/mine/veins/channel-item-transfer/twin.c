#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { _Atomic uint64_t turn; uint64_t a, b; } Slot;
typedef struct { _Atomic uint64_t tail; uint64_t head; Slot slots[64]; } Queue;
static int send(Queue *q, uint64_t a, uint64_t b) {
    uint64_t at = atomic_load_explicit(&q->tail, memory_order_relaxed);
    for (;;) {
        Slot *s = &q->slots[at & 63];
        uint64_t turn = atomic_load_explicit(&s->turn, memory_order_acquire);
        if (turn < at) return 0;
        if (turn == at && atomic_compare_exchange_weak(&q->tail, &at, at + 1)) {
            s->a = a, s->b = b;
            return atomic_store_explicit(&s->turn, at + 1, memory_order_release), 1;
        }
        if (turn > at) at = atomic_load_explicit(&q->tail, memory_order_relaxed);
    }
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 1;
    Queue *q = calloc(1, sizeof *q);
    for (uint64_t i = 0; i < 64; i++) q->slots[i].turn = i;
    for (uint64_t i = 0; i < n; i++) {
        Slot *s = &q->slots[q->head & 63];
        if (!send(q, x, i) || atomic_load_explicit(&s->turn, memory_order_acquire) != q->head + 1) return 1;
        x = s->a * 31 + s->b, atomic_store_explicit(&s->turn, q->head++ + 64, memory_order_release);
    }
    printf("%lu\n", x);
}
