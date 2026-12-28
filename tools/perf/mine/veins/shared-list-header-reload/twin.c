#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct list { const uint64_t *data; uint64_t size; };
struct table { struct list slots; };

__attribute__((noinline)) static uint64_t walk(const struct table *now, uint64_t n) {
    uint64_t at = 7, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        for (;; at = (at + 1) & 511) {
            if (at >= now->slots.size) abort();
            if ((now->slots.data[at] & 3) == 0) break;
        }
        sum = sum * 31 + at;
        at = (at + now->slots.data[at]) & 511;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t *data = malloc(512 * sizeof *data);
    if (argc < 2 || !data) return 1;
    for (uint64_t i = 0; i < 512; i++) data[i] = (i * 389 + 71) & 511;
    struct table *now = malloc(sizeof *now);
    if (!now) return 1;
    now->slots = (struct list){data, 512};
    printf("%llu\n", (unsigned long long)walk(now, strtoull(argv[1], 0, 10)));
}
