#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t table[4096], marks[256] = {0};
    int64_t sums[256];
    for (uint64_t i = 0; i < 4096; i++) {
        table[i] = (uint8_t)(i * 167 >> 3);
        sums[i % 256] = (int64_t)(i % 256 * 8191 % 6151) - 1000;
    }
    for (uint64_t turn = 0; turn < n; turn++) {
        int64_t step = turn & 7;
        for (int i = 0; i < 256; i++) {
            int64_t level = sums[i] + step;
            level = level < 0 ? 0 : level > 4095 ? 4095 : level;
            marks[i] += table[level];
        }
    }
    uint32_t sum = 0;
    for (int i = 0; i < 256; i++) sum = sum * 31 + marks[i];
    printf("%u\n", sum);
}
