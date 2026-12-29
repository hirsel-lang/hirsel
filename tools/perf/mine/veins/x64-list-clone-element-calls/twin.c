#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *p; size_t n; } Str;
static void drop(Str *ks) {
    for (int j = 0; j < 64; ++j) if (ks[j].n) free(ks[j].p);
    free(ks);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 17;
    Str *keys = calloc(64, sizeof(Str));
    keys[0].n = 10; keys[0].p = malloc(10); memcpy(keys[0].p, "member_key", 10);
    for (uint64_t i = 0; i < n; ++i) {
        Str *next = malloc(64 * sizeof(Str));
        for (int j = 0; j < 64; ++j) {
            next[j] = keys[j];
            if (keys[j].n) { next[j].p = malloc(keys[j].n); memcpy(next[j].p, keys[j].p, keys[j].n); }
        }
        uint64_t a = i & 63, b = (i + 13) & 63;
        Str s = next[a]; next[a] = next[b]; next[b] = s;
        acc = acc * 31 ^ next[a].n ^ i;
        drop(keys); keys = next;
    }
    for (int j = 0; j < 64; ++j) acc = acc * 31 ^ (keys[j].n + (uint64_t)j);
    drop(keys); printf("%llu\n", (unsigned long long)acc);
}
