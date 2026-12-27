#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t budget = UINT64_MAX;
static void pay(uint64_t steps) {
    if (budget <= steps) abort();
    budget -= steps;
}
static int continues(const uint8_t *xs, uint64_t len, uint64_t at) { return at < len && (xs[at] & 0xC0) == 0x80; }
__attribute__((noinline)) static uint64_t start(const uint8_t *xs, uint64_t len, uint64_t at) {
    pay(2);
    if (continues(xs, len, at)) {
        uint64_t head = at;
        pay(1);
        for (; head != 0 && continues(xs, len, head); head--) pay(1);
        if (head == at) abort();
    }
    if (at >= len) abort();
    return xs[at];
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *volatile text = "a né中 b";
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        pay(1);
        sum = sum * 31 + start((const uint8_t *)text, 10, i & 7);
    }
    printf("%llu\n", (unsigned long long)sum);
}
