#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t run(const uint8_t *code, uint64_t n) {
    uint64_t x = 17;
    for (uint64_t i = 0; i < n; i++) switch (code[i & 7]) {
        case 0: x ^= i; break;
        case 1: x += i; break;
        case 2: x *= 5; break;
        case 3: x -= i; break;
        case 4: x |= 64; break;
        case 5: x >>= 1; break;
        case 6: x &= 0xffffffff; break;
        default: return x;
    }
    return x;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t code[8];
    for (uint64_t i = 0; i < 8; i++) code[i] = i * 3 % 7;
    printf("%lu\n", run(code, n));
}
