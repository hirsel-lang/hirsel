#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t word = 0x924930a5b74c8d31ULL, count = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t bit = (word ^ i) & 63;
        count += (word >> bit) & 1;
        word = (word | (1ULL << bit)) ^ i;
    }
    uint64_t state[] = {word, count}, sum = 0;
    for (size_t i = 0; i < sizeof state; ++i)
        sum = sum * 31 + ((unsigned char *)state)[i];
    printf("%lu\n", sum);
}
