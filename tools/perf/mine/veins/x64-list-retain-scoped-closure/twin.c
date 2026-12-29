#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t a, b, c, d; } Row;

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), s = 0x52554e5f52455431ULL, acc = 1;
    size_t len = 1024;
    Row *xs = (Row *)malloc(len * sizeof(Row));
    for (size_t i = 0; i < len; i++) {
        s = s * 6364136223846793005ULL + 1442695040888963407ULL;
        xs[i] = (Row){s, s ^ 0x9e3779b97f4a7c15ULL, s >> 17, s << 13};
    }
    for (uint64_t r = 0; r < n; r++) {
        uint64_t key = r * 0x9e3779b97f4a7c15ULL + acc;
        size_t w = 0;
        for (size_t i = 0; i < len; i++) {
            acc += xs[i].b ^ key;
            if ((xs[i].a ^ key) != 0) { if (w != i) xs[w] = xs[i]; w++; }
        }
        len = w;
    }
    printf("%llu\n", (unsigned long long)(acc ^ (uint64_t)len));
    free(xs);
}
