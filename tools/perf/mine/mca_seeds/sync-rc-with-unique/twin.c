#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint64_t rc;
    uint64_t val;
} Counter;

__attribute__((noinline))
static uint64_t kernel(Counter *c, uint64_t n) {
    for (uint64_t i = 0; i < n; i++) {
        if (c->rc == 1) {
            c->val = c->val * 6364136223846793005ULL + (i + 1ULL);
        }
    }
    return c->val;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    Counter *c = malloc(sizeof(Counter));
    c->rc = 1;
    c->val = 1;
    uint64_t ans = kernel(c, n);
    free(c);
    printf("%llu\n", (unsigned long long)ans);
    return 0;
}
