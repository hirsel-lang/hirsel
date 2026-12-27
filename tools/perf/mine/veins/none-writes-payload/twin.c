#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct {
    uint64_t some, at[216];
} stack;
__attribute__((noinline)) static void begin(stack *s, uint64_t used) {
    s->some = used % 1024 == 0;
    if (s->some)
        for (int i = 0; i < 216; i++) s->at[i] = used;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t sum = 0, n = strtoull(argv[1], 0, 10);
    for (uint64_t i = 0; i < n; i++) {
        stack s;
        begin(&s, i + 1);
        sum = sum * 31 + (s.some ? s.at[i % 216] : i);
    }
    printf("%lu\n", sum);
}
