#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef uint32_t Lane __attribute__((vector_size(16)));
static __attribute__((noinline)) Lane stirred(Lane a, uint64_t rounds) {
    for (uint64_t i = 0; i < rounds; i++)
        a = __builtin_shuffle(a, (Lane){1, 2, 3, 0}) + (a ^ (a << 5));
    return a;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    Lane a = {1, 2, 3, 4}, b = {5, 6, 7, 8};
    for (uint64_t i = 0; i < n; i++) {
        a ^= stirred(b, i & 1);
        b += stirred(a, 1);
    }
    for (int i = 0; i < 4; i++) sum = sum * 31 + a[i];
    for (int i = 0; i < 4; i++) sum = sum * 31 + b[i];
    printf("%llu\n", (unsigned long long)sum);
}
