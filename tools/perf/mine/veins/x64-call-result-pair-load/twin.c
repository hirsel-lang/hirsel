#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t hi, lo;
} Word;
typedef struct {
    uint64_t top;
    Word w;
} Product;

__attribute__((noinline)) static Product mul_add(Word w, uint64_t factor, uint64_t addend) {
    unsigned __int128 p = (unsigned __int128)w.lo * factor;
    uint64_t middle = p >> 64;
    return (Product){middle, {w.hi * factor + middle, (uint64_t)p + addend}};
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    Word w = {1, 0x9e3779b97f4a7c15u};
    for (uint64_t i = 0; i < n; i++) {
        Product p = mul_add(w, 0xd1342543de82ef95u, i);
        sum = (sum << 7 | sum >> 57) + p.top;
        w = p.w;
    }
    printf("%lu\n", sum ^ w.hi ^ w.lo);
}
