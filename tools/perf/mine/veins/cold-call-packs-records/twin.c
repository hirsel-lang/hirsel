#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint32_t tag, len; uint64_t bits; } Reg;

__attribute__((noinline, cold)) static uint64_t slow(Reg a, Reg b) {
    if (a.tag > b.tag) return slow(b, a);
    return a.bits ^ b.bits ^ a.len;
}

int main(int argc, char **argv) {
    if (!argv[1]) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 17;
    uint64_t size = (uint64_t)argc * 32;
    Reg *regs = malloc(size * sizeof(Reg));
    for (uint64_t i = 0; i < size; ++i) regs[i] = (Reg){1 + (uint32_t)i / 63, i, i * 19};
    for (uint64_t i = 0; i < n; ++i) {
        if ((i & 63) >= size || ((i >> 6) & 63) >= size) abort();
        Reg a = regs[i & 63], b = regs[(i >> 6) & 63];
        uint64_t x = a.tag == 1 && b.tag == 1 ? a.bits - b.bits : slow(a, b);
        sum = ((sum << 7) | (sum >> 57)) ^ x;
    }
    free(regs);
    printf("%" PRIu64 "\n", sum);
}
