#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t id, endpoint, load; } Service;

__attribute__((noinline)) static uint64_t walk(const Service *slots, uint64_t size, uint64_t n) {
    uint64_t at = 7, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        if (at >= size) abort();
        sum += slots[at].load;
        at = slots[at].endpoint;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    Service *slots = malloc(512 * sizeof(Service));
    for (uint64_t i = 0; i < 512; i++) slots[i] = (Service){i, (i * 389 + 71) & 511, i * i + 3};
    printf("%llu %llu\n", (unsigned long long)walk(slots, 512, n), (unsigned long long)walk(slots, 512, n + 1));
}
