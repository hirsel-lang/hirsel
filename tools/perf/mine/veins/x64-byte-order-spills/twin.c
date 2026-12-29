#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { unsigned char *ptr; size_t len, cap; } Key;

static inline int compare_key(Key a, Key b) {
    for (size_t i = 0; i < 24; i++) {
        if (a.ptr[i] < b.ptr[i]) return -1;
        if (a.ptr[i] > b.ptr[i]) return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), h = 1;
    Key **keys = malloc(256 * sizeof(Key *));
    for (size_t i = 0; i < 256; i++) {
        keys[i] = malloc(sizeof(Key));
        *keys[i] = (Key){calloc(24, 1), 24, 24};
        keys[i]->ptr[7] = (unsigned char)i;
    }
    for (uint64_t i = 0; i < n; i++) {
        Key a = *keys[h & 255], b = *keys[i & 255];
        int cmp = compare_key(a, b);
        h = h * 31 + 1 + (cmp > 0) - (cmp < 0);
    }
    printf("%llu\n", (unsigned long long)h);
    for (size_t i = 0; i < 256; i++) { free(keys[i]->ptr); free(keys[i]); }
    free(keys);
}
