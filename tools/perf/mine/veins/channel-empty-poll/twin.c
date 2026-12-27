#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { _Atomic uint64_t depth; uint64_t head, items[64]; } Queue;
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), x = 1;
    Queue *q = calloc(1, sizeof *q);
    if (!q) return 1;
    for (uint64_t i = 0; i < n; i++) {
        if (atomic_load_explicit(&q->depth, memory_order_acquire) != 0) {
            x ^= q->items[q->head++ & 63];
            atomic_fetch_sub_explicit(&q->depth, 1, memory_order_release);
        } else {
            x = x * 31 + i;
        }
    }
    printf("%lu\n", x);
}
