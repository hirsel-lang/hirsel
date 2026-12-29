#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noipa)) static void step(const uint32_t *row, const uint32_t *col,
    const uint32_t *weight, const uint32_t *x, uint32_t *y, size_t rows, size_t count, size_t size) {
    size_t k = 0;
    for (size_t u = 0; u < rows; u++) {
        uint32_t sum = 0;
        for (; k < row[u + 1] && k < count; k++) {
            if (col[k] >= size) abort();
            sum += weight[k] * x[col[k]];
        }
        if (u >= size) abort();
        y[u] = sum;
    }
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t row[] = {0, 1, 3, 7, 9, 10, 14, 16, 19};
    uint32_t col[] = {2, 0, 4, 1, 3, 5, 6, 2, 4, 7, 0, 1, 4, 6, 3, 5, 1, 2, 7};
    uint32_t w[] = {3, 1, 2, 3, 4, 2, 6, 7, 1, 6, 3, 4, 5, 6, 7, 1, 2, 3, 5};
    uint32_t a[] = {1, 2, 3, 4, 5, 6, 7, 8}, b[8] = {0};
    for (uint64_t i=0; i<n; i++) {
        step(row,col,w,a,b,8,19,8); step(row,col,w,b,a,8,19,8);
    }
    for (int i=0; i<8; i++) printf("%08x%08x",a[i],b[i]);
    putchar('\n');
}
