#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { double a, b; } Delays;
static uint64_t bits(double x) { uint64_t b; memcpy(&b, &x, 8); return b; }
__attribute__((noinline)) static void line(const Delays *z, uint64_t sum) {
    printf("%lu\n", (unsigned long)(sum ^ bits(z->a) ^ bits(z->b)));
}
static double step(Delays *z, double x) {
    double y = 0.0625 * x + z->a;
    z->a = 0.0625 * x - -1.375 * y + z->b;
    z->b = 0.0625 * x - 0.9999999999 * y;
    return y;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    Delays z = {0, 0};
    double *ys = malloc(8 * sizeof *ys);
    for (uint64_t i = 0; i < n; i++) {
        ys[0] = step(&z, (double)(int64_t)(i % 5));
        __asm__("" : : "r"(ys) : "memory");
        sum = (sum << 5 | sum >> 59) + bits(ys[0]);
    }
    line(&z, sum);
}
