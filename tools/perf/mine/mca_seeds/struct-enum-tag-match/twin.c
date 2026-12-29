#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef enum { OP_ADD, OP_SUB, OP_MUL, OP_XOR, OP_ROT, OP_MIX } Op;

__attribute__((noinline)) static uint64_t kernel(const uint8_t *ops, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t acc = 0x12345678ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t v = i * 7ULL + 3ULL;
        switch (ops[i & mask]) {
            case OP_ADD: acc += v; break;
            case OP_SUB: acc -= v; break;
            case OP_MUL: acc *= (v | 1ULL); break;
            case OP_XOR: acc ^= v; break;
            case OP_ROT: acc = ((acc << 5) | (acc >> 59)) ^ v; break;
            case OP_MIX: acc = (acc >> 3) + v; break;
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint8_t ops[256];
    for (uint64_t i = 0; i < 256; i++) ops[i] = (uint8_t)((i * 5ULL + 1ULL) % 6ULL);
    printf("%llu\n", (unsigned long long)kernel(ops, 256, n));
}
