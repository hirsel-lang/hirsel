#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef uint32_t v8 __attribute__((vector_size(32)));
#define T(x) ((x >> 7 | x << 25) + m)
#define T10(a) a = T(a), a = T(a), a = T(a), a = T(a), a = T(a), a = T(a), a = T(a), a = T(a), a = T(a), a = T(a)
__attribute__((target("avx2,tune=haswell"), noinline)) static void run(v8 *s, uint64_t n) {
    v8 a = *s, m = {1, 2, 3, 4, 5, 6, 7, 8};
    for (; n; n--) {
        T10(a), T10(a), T10(a), T10(a);
        T10(a), T10(a), T10(a), T10(a);
    }
    *s = a;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    v8 s = {5, 5, 5, 5, 5, 5, 5, 5};
    uint64_t sum = 0;
    run(&s, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 8; i++) sum = sum * 31 + s[i];
    printf("%lu\n", sum);
}
