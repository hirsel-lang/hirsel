#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), table[256];
    for (uint64_t i = 0; i < 256; i++) table[i] = i << 32 | (i & 8) << 4 | (5 + (i & 7));
    uint64_t data = 1, count = 0, sum = 0, e = table[1];
    for (uint64_t i = 0; i < n; i++) {
        data |= i * 0x9e3779b97f4a7c15u << (count & 63);
        count |= 56;
        uint64_t rest = data >> (e & 63);
        count = (count - e) & 63;
        if (!(e & 128)) {
            sum += e >> 32;
            data = rest;
            e = table[data & 255];
            continue;
        }
        uint64_t d = table[rest & 255];
        sum = sum * 31 + (d >> 32 ^ rest >> (d >> 8 & 63));
        count = (count - d) & 63;
        data = rest >> (d & 63);
        e = table[data & 255];
    }
    printf("%llu\n", (unsigned long long)(sum ^ data ^ count << 56));
}
