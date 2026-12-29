#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t a, b; } Pair;

static inline int less_pair(Pair x, Pair y, uint64_t bias) {
    uint64_t xw = x.a + bias, yw = y.a + bias;
    return xw != yw ? xw > yw : x.b < y.b;
}

static void qsort_pair(Pair *a, int lo, int hi, uint64_t bias, int rev) {
    if (hi - lo <= 1) return;
    Pair p = a[lo + (hi - lo) / 2];
    int i = lo, j = hi - 1;
    while (i <= j) {
        while (rev ? less_pair(p, a[i], bias) : less_pair(a[i], p, bias)) i++;
        while (rev ? less_pair(a[j], p, bias) : less_pair(p, a[j], bias)) j--;
        if (i <= j) { Pair t = a[i]; a[i] = a[j]; a[j] = t; i++; j--; }
    }
    if (lo < j + 1) qsort_pair(a, lo, j + 1, bias, rev);
    if (i < hi) qsort_pair(a, i, hi, bias, rev);
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), s = 0x4c495354ULL, acc = 0;
    Pair base[256], work[256];
    for (int i = 0; i < 256; i++) { s = s * 6364136223846793005ULL + 1442695040888963407ULL; base[i] = (Pair){ s & 1023ULL, s >> 32 }; }
    for (uint64_t r = 0; r < n; r++) { memcpy(work, base, sizeof(base)); qsort_pair(work, 0, 256, r & 7ULL, (int)(r & 1)); acc += work[0].b ^ work[255].b; }
    printf("%llu\n", (unsigned long long)acc);
}
