#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef uint32_t v8 __attribute__((vector_size(32)));
typedef uint16_t h16 __attribute__((vector_size(32)));
#define HALF(x) ((v8)__builtin_shuffle((h16)(x), (h16){1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10, 13, 12, 15, 14}))
__attribute__((target("avx2,tune=haswell"), noinline)) static void run(uint32_t *s, uint64_t n) {
    v8 a, b;
    memcpy(&a, s, 32);
    memcpy(&b, s + 8, 32);
    for (; n; n--) {
        a = HALF(a + b);
        b = HALF(b ^ a);
    }
    memcpy(s, &a, 32);
    memcpy(s + 8, &b, 32);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint32_t s[16];
    uint64_t sum = 0;
    for (int i = 0; i < 16; i++) s[i] = i + 1;
    run(s, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 16; i++) sum = sum * 31 + s[i];
    printf("%lu\n", sum);
}
