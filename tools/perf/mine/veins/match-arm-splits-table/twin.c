#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t rot(uint64_t x, int k) { return x << k | x >> (64 - k); }
enum op { A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P };
static const uint8_t ops[16] = {A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P};
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0, x = 0x572a6b1f03d49c8eULL;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t k = i * 0x9e3779b97f4a7c15ULL;
        switch ((enum op)ops[k >> 60]) {
        case A: x = x * 0x9e3779b97f4a7c15ULL ^ i; break;
        case B: case C: case D: x = rot(x, 9) ^ i; break;
        case E: case F: x = ~x ^ x >> 7; break;
        case G: x = (x ^ i) * 0xff51afd7ed558ccdULL; break;
        case H: case I: x = (x - k) ^ i; break;
        case J: x = rot(x, 31) ^ k; break;
        case K: case L: x = x * 5 ^ k; break;
        case M: x ^= x << 13; break;
        case N: case O: x = (x + (x << 21)) ^ i; break;
        case P: x = rot(~x, 17); break;
        }
    }
    for (unsigned j = 0; j < 8; ++j) sum = sum * 31 + ((x >> (j * 8)) & 255);
    printf("%lu\n", sum);
}
