#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t probe(const uint64_t *slots, uint64_t len, uint64_t hash) {
    if (len == 0) abort();
    uint64_t mask = len - 1, slot = hash & mask;
    for (;;) {
        uint64_t entry = slots[slot];
        if (entry == 0 || ((entry ^ hash) >> 32) == 0) return slot;
        slot = (slot + 1) & mask;
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t *slots = calloc(1024, sizeof(uint64_t));
    for (uint64_t i = 0; i < 1024; i++)
        if ((i & 31) != 31) slots[i] = (((i + 1) * 0x9e3779b97f4a7c15ULL) & 0xffffffff00000000ULL) | (i + 1);
    uint64_t sum = 0, h = 0x123456789abcdef1ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t s = probe(slots, 1024, h);
        sum = sum * 31 + (s ^ slots[s]);
        h = (h ^ s) * 0x9e3779b97f4a7c15ULL + (i + 1);
    }
    printf("%llu\n", (unsigned long long)sum);
    free(slots);
    return 0;
}
