#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef uint32_t u8x __attribute__((vector_size(32), aligned(4), may_alias));
__attribute__((noinline, target_clones("avx2", "default"))) static void turn(uint32_t *s) {
    uint32_t w[3][8];
    u8x a = *(u8x *)s, b = *(u8x *)(s + 8), c = *(u8x *)(s + 16);
    *(u8x *)w[0] = (a + c) ^ (b >> 7);
    *(u8x *)w[1] = (b + a) ^ (c >> 9);
    *(u8x *)w[2] = (c + b) ^ (a << 5);
    u8x e = *(u8x *)w[0], f = *(u8x *)w[1];
    *(u8x *)s = (e + c) ^ (f >> 5);
    *(u8x *)(s + 8) = (f + a) ^ (e >> 3);
    *(u8x *)(s + 16) = (e + b) ^ *(u8x *)w[2];
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint32_t s[24], sum = 0;
    for (uint32_t i = 0; i < 24; i++) s[i] = i < 8 ? i + 1 : 9;
    for (uint64_t i = strtoull(argv[1], 0, 10); i > 0; i--) turn(s);
    for (int i = 0; i < 24; i++) sum = sum * 31 + s[i];
    printf("%u\n", sum);
}
