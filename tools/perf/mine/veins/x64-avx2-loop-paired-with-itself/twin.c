#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef uint32_t v4 __attribute__((vector_size(16)));
#define TURN(x) ((x) >> 12 | (x) << 20)
__attribute__((target("avx2,tune=haswell"), noinline)) static void run(v4 *s, uint64_t n) {
    v4 a = s[0], b = s[1], c = s[2], d = s[3];
    for (; n; n--) {
        c += TURN(d ^ a);
        b = TURN(b ^ c);
        a = __builtin_shuffle(a, (v4){3, 0, 1, 2}) + b;
        d = TURN(__builtin_shuffle(d, (v4){2, 3, 0, 1}) ^ a);
        c = __builtin_shuffle(c, (v4){1, 2, 3, 0}) + d;
        b = TURN(b ^ c);
    }
    s[0] = a, s[1] = b, s[2] = c, s[3] = d;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    v4 s[4] = {{1, 2, 3, 4}, {5, 6, 7, 8}, {9, 10, 11, 12}, {13, 14, 15, 16}};
    uint64_t sum = 0;
    run(s, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 16; i++) sum = sum * 31 + s[i / 4][i % 4];
    printf("%lu\n", sum);
}
