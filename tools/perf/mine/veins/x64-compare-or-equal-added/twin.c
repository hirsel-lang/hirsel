#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noipa)) static uint64_t climb(const uint32_t *xs, uint64_t size) {
    uint64_t at = 0;
    for (uint64_t i = 1; i < size; i++) {
        if (at >= size) abort();
        at += xs[at] <= xs[i];
    }
    return at;
}

int main(int argc, char **argv) {
    uint32_t *xs = malloc(4096);
    for (uint32_t i = 0; i < 1024; i++) xs[i] = i * 389 % 1024;
    uint64_t sum = 0, n = strtoull(argv[1], 0, 10);
    for (uint64_t i = 0; i < n; i++) {
        xs[i % 1024] = (uint32_t)(sum % 1024);
        sum = sum * 31 + climb(xs, 1024);
    }
    printf("%llu\n", (unsigned long long)sum);
}
