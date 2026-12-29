#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t ends = i * 0x9e3779b97f4a7c15ULL & 0x0808080808080808ULL;
        uint64_t text = i * 0xd1342543de82ef95ULL;
        while (ends != 0) {
            uint64_t bit = ends & -ends;
            uint64_t before = bit - 1;
            sum += text & before;
            text &= ~before;
            ends ^= bit;
        }
    }
    printf("%llu\n", (unsigned long long)sum);
}
