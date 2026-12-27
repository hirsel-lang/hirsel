#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 7;
    double x = 12345.75;
    (void)argc;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t whole = x > -1.0 && x < 18446744073709551616.0 ? (uint64_t)x : 0;
        sum = sum * 31 + whole;
        x = x * 1.25 + 3.5;
        if (x > 1.0e15) x = (double)(i & 1023);
    }
    printf("%llu\n", (unsigned long long)sum);
}
