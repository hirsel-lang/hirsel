#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint64_t Lane __attribute__((vector_size(32)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Lane step = {0x9e3779b97f4a7c15, 0xbf58476d1ce4e5b9, 0x94d049bb133111eb, 0xd6e8feb86659fd93};
    Lane a = {1, 2, 3, 4}, b = {50, 60, 70, 80};
    for (uint64_t i = 0; i < n; i++) {
        a += step & ~b;
        b += step & ~a;
    }
    uint64_t lanes[8];
    memcpy(lanes, &a, 32);
    memcpy(lanes + 4, &b, 32);
    uint64_t sum = 0;
    for (int i = 0; i < 8; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
