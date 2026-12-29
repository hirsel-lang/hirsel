#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint8_t tab_a[256], tab_b[256];

static void init_tabs(void) {
    for (int i = 0; i < 256; i++) {
        tab_a[i] = (uint8_t)((i * 13 + 17) & 255);
        tab_b[i] = (uint8_t)((i * 13 + 53) & 255);
    }
}

__attribute__((noinline))
static uint64_t lookup(int kind, uint64_t x) {
    const uint8_t *tab = kind == 0 ? tab_a : tab_b;
    return tab[x & 255];
}

int main(int argc, char **argv) {
    init_tabs();
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        int k = (int)((sum ^ i) & 1);
        sum = sum * 31 + lookup(k, sum ^ i);
    }
    printf("%llu\n", (unsigned long long)sum);
}
