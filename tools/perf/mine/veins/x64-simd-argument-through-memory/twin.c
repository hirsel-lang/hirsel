#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t Lane __attribute__((vector_size(16)));

static Lane mix(Lane x, Lane y) {
    Lane a = x + y, b = (a << 7 | a >> 25) ^ y;
    Lane c = b + a, d = (c << 9 | c >> 23) ^ b;
    Lane e = d + c;
    return (e << 13 | e >> 19) ^ d;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Lane a = {1, 2, 3, 4}, b = {50, 60, 70, 80};
    for (uint64_t i = 0; i < n; i++) {
        a = mix(a, b);
        b = mix(b, a);
    }
    uint8_t lanes[32];
    memcpy(lanes, &a, 16);
    memcpy(lanes + 16, &b, 16);
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
