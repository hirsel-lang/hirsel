#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t val;
} Snap;

__attribute__((noinline))
static uint64_t kernel(_Atomic(Snap *) *slot, Snap *a, Snap *b, uint64_t n) {
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        Snap *next = ((i & 1ULL) == 0ULL) ? a : b;
        atomic_store_explicit(slot, next, memory_order_release);
        Snap *cur = atomic_load_explicit(slot, memory_order_acquire);
        sum += cur->val ^ i;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Snap a = { 0x9e3779b97f4a7c15ULL };
    Snap b = { 0xbf58476d1ce4e5b9ULL };
    _Atomic(Snap *) slot;
    atomic_init(&slot, &a);
    printf("%llu\n", (unsigned long long)kernel(&slot, &a, &b, n));
    return 0;
}
