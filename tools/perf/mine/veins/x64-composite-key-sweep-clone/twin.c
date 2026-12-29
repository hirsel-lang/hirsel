#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { const char *p; size_t len; } Bytes;
typedef struct { Bytes name, key; uint64_t order; uint32_t branch; } Key;
static int compare(Bytes a, Bytes b) {
    int r = memcmp(a.p, b.p, a.len < b.len ? a.len : b.len);
    return r ? r : (a.len > b.len) - (a.len < b.len);
}
static int cmp(const Key *a, const Key *b) {
    int r = compare(a->name, b->name); if (!r) r = compare(a->key, b->key);
    if (!r) r = (a->order > b->order) - (a->order < b->order);
    return r ? r : (a->branch > b->branch) - (a->branch < b->branch);
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    Bytes name = {"family", 6}, key = {"ready", 5}; Key entries[32];
    for (unsigned i = 0; i < 32; i++) entries[i] = (Key){name, key, i+1, i};
    for (uint64_t i = 0; i < n; i++) {
        uint64_t hit = 0;
        for (const Key *p = entries; p != entries + 32; p++) {
            Key lo = {name, key, 0, 0}, hi = {name, key, UINT64_MAX, UINT32_MAX};
            if (cmp(p, &lo) <= 0 || cmp(p, &hi) > 0) break;
            hit = hit * 31 + p->order; if (p->branch == (i & 31)) break;
        }
        sum = sum * 31 + hit;
    }
    printf("%llu\n", (unsigned long long)sum);
}
