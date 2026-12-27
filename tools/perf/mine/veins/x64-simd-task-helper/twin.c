#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef uint32_t Lane __attribute__((vector_size(16)));
static Lane mix(Lane a, Lane b) { return __builtin_shuffle(a, b, (Lane){1, 4, 3, 6}) + b; }
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    Lane a = {1, 2, 3, 4}, b = {5, 6, 7, 8};
    for (uint64_t i = 0; i < n; i++) {
        a = mix(a, b);
        b = mix(b, a);
    }
    a ^= b;
    for (int i = 0; i < 4; i++) sum = sum * 31 + a[i];
    printf("%llu\n", (unsigned long long)sum);
}
