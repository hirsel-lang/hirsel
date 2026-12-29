#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
__attribute__((noipa)) static size_t map(const uint8_t *restrict s, uint8_t *restrict d, uint32_t *restrict ids,
        uint32_t *restrict old, const size_t r[4], size_t len, size_t space, size_t count) {
    size_t next = r[2], bias = 7 - r[2], end = (r[0] + r[1]) * 4;
    if (end > len || end > space) abort();
    for (size_t at = r[0] * 4; at < end; at += 4) {
        uint32_t word; memcpy(&word, s + at, 4);
        size_t v = word - r[3];
        if (v >= count) abort();
        uint32_t id = ids[v];
        if (id == UINT32_MAX) { if (next >= count) abort(); ids[v] = id = next + bias; old[next++] = v; }
        memcpy(d + at, &id, 4);
    }
    return next;
}
int main(int argc, char **argv) {
    static uint8_t s[16384], d[16384];
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (int i = 0; i < 4096; i++) s[i * 4] = 2 + i * 43 % 251;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t ids[256], old[256] = {0};
        memset(ids, 0xff, sizeof ids);
        sum = sum * 31 % 1000003 + map(s, d, ids, old, (size_t[]){i%3, 4092, i%3, i%3}, sizeof s, sizeof d, 256);
        sum += d[i % 4096 * 4] * 7 + old[i % 251];
    }
    printf("%lu\n", sum);
}
