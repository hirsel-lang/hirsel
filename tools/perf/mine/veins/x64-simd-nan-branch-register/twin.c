#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef float Four __attribute__((vector_size(16)));
typedef float Near __attribute__((vector_size(16), aligned(4), may_alias));
#define AT(c) (*(Near *)(lines[i & 1] + (c) + at))
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    volatile uint64_t c[4] = {0, 37, 74, 111};
    Four cool = {.125f, .0625f, .03125f, .09375f}, damped = {1, 2, 3, 4};
    float *lines[2] = {malloc(576), malloc(576)};
    for (int i = 0; i < 288; i++) lines[i / 144][i % 144] = .5f;
    uint64_t c0 = c[0], c1 = c[1], c2 = c[2], c3 = c[3];
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = i % 8 * 4;
        Four p0 = AT(c0), p1 = AT(c1), p2 = AT(c2), p3 = AT(c3);
        damped = (((damped * cool + p0) * cool + p1) * cool + p2) * cool + p3;
        AT(c0) = damped;
        AT(c1) = p0 * cool;
        AT(c3) = p3 + cool;
    }
    uint32_t sum = 0;
    for (int i = 0; i < 288; i++) { uint32_t b; memcpy(&b, &lines[i / 144][i % 144], 4); sum = sum * 31 + b; }
    printf("%u\n", sum);
}
