#define _POSIX_C_SOURCE 200809L
#include "window.h"

typedef struct {
    int a, b, c;
    int sa, sb, sc;
    int axis, backward, nx, ny;
} View;

static View shape(const char *row, int large) {
    int n = large ? 16 : 7, m = large ? 128 : 33, k = large ? 256 : 130;
    View v = {n, m, k, m*k, k, 1, -1, strstr(row, "_bwd") != NULL, n*m*k, 1};
    if (strstr(row, "_strided_")) { v.c /= 2; v.sc = 2; }
    if (strstr(row, "_broadcast_")) { v.sa = 0; v.nx = m*k; }
    if (strstr(row, "_transposed_")) { v.a = k; v.c = n; v.sa = 1; v.sc = m*k; }
    if (strstr(row, "_last_")) { v.axis = 2; v.ny = v.a*v.b; }
    if (strstr(row, "_first_")) { v.axis = 0; v.ny = v.b*v.c; }
    return v;
}

__attribute__((noinline))
static float step(View v, const float *restrict x, float *restrict y, float *restrict dx) {
    memset(y, 0, v.ny * sizeof *y);
    for (int i = 0; i < v.a; ++i)
        for (int j = 0; j < v.b; ++j) {
            const float *p = x + i*v.sa + j*v.sb;
            if (v.axis == 0) {
                for (int k = 0; k < v.c; ++k)
                    y[j*v.c+k] += p[k*v.sc];
            } else {
                int index = v.axis == 2 ? i*v.b+j : 0;
                float sum = y[index];
                for (int k = 0; k < v.c; ++k) sum += p[k*v.sc];
                y[index] = sum;
            }
        }
    if (!v.backward) return 0;
    float loss = 0;
    for (int j = 0; j < v.ny; ++j) loss += y[j];
    memset(dx, 0, v.nx * sizeof *dx);
    for (int i = 0; i < v.a; ++i)
        for (int j = 0; j < v.b; ++j)
            for (int k = 0; k < v.c; ++k)
                dx[i*v.sa+j*v.sb+k*v.sc] += 1;
    return loss;
}

int main(int argc, char **argv) {
    if (argc < 6) return 2;
    const char *row = argv[1], *size = argv[2];
    int iters = atoi(argv[3]);
    View v = shape(row, !strcmp(size, "large"));
    float *x = load(argv[4], "reduce", size, v.nx);
    float *y = (float *)malloc(v.ny * sizeof(float));
    float *dx = v.backward ? (float *)malloc(v.nx * sizeof(float)) : NULL;
    if (!y || (v.backward && !dx)) abort();
    perf_open(argc, argv);
    float loss = step(v, x, y, dx);
    toggle("enable\n");
    int64_t start = now_ns();
    for (int it = 0; it < iters; ++it) {
        loss = step(v, x, y, dx);
        __asm__ volatile("" : : "r"(y), "r"(dx) : "memory");
    }
    int64_t elapsed = now_ns() - start;
    toggle("disable\n");
    FILE *f = fopen(argv[5], "wb");
    if (!f) abort();
    if (v.backward) dump(f, &loss, 1);
    dump(f, y, v.ny);
    if (v.backward) dump(f, dx, v.nx);
    report(f, row, size, iters, elapsed);
    free(x); free(y); free(dx);
}
