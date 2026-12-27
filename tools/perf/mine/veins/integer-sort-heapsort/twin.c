#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void sort(uint64_t *a, uint64_t *b, uint64_t n) {
    if (n < 2) return;
    uint64_t h = n / 2, i = 0, j = h;
    sort(a, b, h);
    sort(a + h, b, n - h);
    for (uint64_t k = 0; k < n; k++)
        b[k] = j == n || (i < h && a[i] <= a[j]) ? a[i++] : a[j++];
    memcpy(a, b, n * sizeof *a);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 88172645463325252u, sum = 0;
    static uint64_t keys[256], space[256];
    for (uint64_t i = 0; i < n; i++) {
        x ^= x << 13, x ^= x >> 7, x ^= x << 17;
        keys[i & 255] = x;
        if ((i & 255) == 255) {
            sort(keys, space, 256);
            for (int k = 0; k < 256; k++) sum = sum * 31 + keys[k];
        }
    }
    printf("%lu\n", sum);
}
