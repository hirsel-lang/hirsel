#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint32_t r32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static void w32(uint8_t *p, uint32_t v) { memcpy(p, &v, 4); }
__attribute__((noinline))
static uint32_t rewrite(const uint8_t *src, uint8_t *dst, uint32_t *map, uint64_t end, uint32_t seed) {
    uint32_t next = seed;
    for (uint64_t k = 0; k < end; k++) {
        uint64_t at = k * 4, v = r32(src + at) & 255;
        uint32_t id = map[v];
        if (id == 0xffffffffu) { id = next; map[v] = id; next += 1; }
        w32(dst + at, id);
    }
    return next;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t src[1024] = {0}, dst[1024] = {0}; uint32_t map[256];
    for (uint64_t i = 0; i < 256; i++) map[i] = 0xffffffffu;
    for (uint64_t i = 0; i < n; i++) {
        map[i & 255] = 0xffffffffu;
        w32(src + (i & 255) * 4, (uint32_t)((i ^ (i >> 3)) & 255));
        sum = sum * 31 + rewrite(src, dst, map, 256 - (i & 1), (uint32_t)(i + 1));
    }
    for (uint64_t i = 0; i < 1024; i++) sum = sum * 31 + dst[i];
    return printf("%llu\n", (unsigned long long)sum), 0;
}
