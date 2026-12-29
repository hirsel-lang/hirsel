#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { char *k; uint64_t len, hash, val; } Entry;
typedef struct { Entry *e; uint32_t *idx; uint64_t mask; } Table;
static uint64_t hash_str(const char *s, uint64_t len) {
    uint64_t h = 0x243f6a8885a308d3ULL ^ len, a = 0, b = 0;
    if (len >= 8) { memcpy(&a, s, 8); memcpy(&b, s + len - 8, 8); }
    __uint128_t m = (__uint128_t)(h ^ a) * (0xe7037ed1a0b529dbULL ^ b);
    return (uint64_t)(m ^ (m >> 64)) | (1ULL << 63);
}
static const uint64_t *table_get(const Table *t, const char *k, uint64_t len) {
    uint64_t h = hash_str(k, len);
    for (uint64_t s = h & t->mask; t->idx[s]; s = (s + 1) & t->mask) {
        Entry *e = &t->e[t->idx[s] - 1]; if (e->hash == h && e->len == len && memcmp(e->k, k, len) == 0) return &e->val;
    }
    return NULL;
}
int main(int argc, char **argv) {
    (void)argc; uint64_t n = strtoull(argv[1], 0, 10), lens[64], sum = 0; char *keys[64];
    Table t = { calloc(64, sizeof(Entry)), calloc(256, sizeof(uint32_t)), 255 };
    for (uint64_t i = 0; i < 64; i++) {
        keys[i] = malloc(32); lens[i] = (uint64_t)snprintf(keys[i], 32, "svc-%llu:reg-%llu", (unsigned long long)(i / 4), (unsigned long long)(i & 3));
        uint64_t h = hash_str(keys[i], lens[i]), s = h & t.mask; t.e[i] = (Entry){ keys[i], lens[i], h, i * 17 + 3 };
        while (t.idx[s]) s = (s + 1) & t.mask; t.idx[s] = (uint32_t)(i + 1);
    }
    for (uint64_t i = 0; i < n; i++) { uint64_t k = (i ^ (sum & 63)) & 63; const uint64_t *v = table_get(&t, keys[k], lens[k]); if (v) sum = sum * 31 + (*v + (i & 7)); }
    printf("%llu\n", (unsigned long long)sum);
}
