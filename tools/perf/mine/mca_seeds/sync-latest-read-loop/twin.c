#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t a;
    uint64_t b;
} Snap;

__attribute__((noinline))
static uint64_t kernel(_Atomic(Snap *) *slot, uint64_t n) {
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        Snap *s = atomic_load_explicit(slot, memory_order_acquire);
        sum += (s->a ^ i) + s->b;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Snap snap = { 0x9e3779b97f4a7c15ULL, 17ULL };
    _Atomic(Snap *) slot;
    atomic_init(&slot, &snap);
    printf("%llu\n", (unsigned long long)kernel(&slot, n));
    return 0;
}
