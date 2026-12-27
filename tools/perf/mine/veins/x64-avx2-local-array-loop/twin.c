#include <stdio.h>
#include <stdlib.h>
typedef unsigned words __attribute__((vector_size(32)));

__attribute__((target("avx2"), noinline)) static void run(words *out, unsigned long n) {
    words s[16];
    for (int i = 0; i < 16; i++)
        for (int j = 0; j < 8; j++) s[i][j] = i * 0x9E37 + 1 + j;
    for (unsigned long i = 0; i < n; i++) {
        s[0] = (s[0] + s[4]) ^ (s[12] >> 7);
        s[1] = (s[1] + s[5]) ^ (s[13] >> 7);
        s[2] = (s[2] + s[6]) ^ (s[14] >> 7);
        s[3] = (s[3] + s[7]) ^ (s[15] >> 7);
        s[4] = s[8] + s[0];
        s[5] = s[9] + s[1];
        s[12] = s[10] + s[2];
        s[13] = s[11] + s[3];
    }
    for (int i = 0; i < 16; i++) out[i] = s[i];
}

int main(int argc, char **argv) {
    words s[16];
    unsigned long sum = 0;
    if (!__builtin_cpu_supports("avx2")) return 2;
    run(s, strtoul(argv[1], 0, 10));
    for (int i = 0; i < 128; i++) sum = sum * 31 + s[i / 8][i % 8];
    printf("%lu\n", sum);
}
