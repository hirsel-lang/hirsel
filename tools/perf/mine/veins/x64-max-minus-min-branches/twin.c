#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define MIN(a, b) ((a) < (b) ? (a) : (b))

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint64_t a = 0x9e3779b97f4a7c15, b = 0x2545f4914f6cdd1d;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t apart = MAX(a, b) - MIN(a, b);
        sum = sum * 31 + apart;
        a = b + i;
        b = apart ^ sum;
    }
    printf("%llu\n", (unsigned long long)sum);
}
