#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int64_t div_floor(int64_t a, int64_t b) {
    int64_t q = a / b, r = a % b;
    return r != 0 && (r < 0) != (b < 0) ? q - 1 : q;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0, x = 951793199;
    for (uint64_t i = 0; i < n; i++) {
        int64_t minute = div_floor(x, 60);
        int64_t day = div_floor(minute, 1440);
        int64_t era = div_floor(day, 146097);
        sum = sum * 31 + (minute ^ day ^ era);
        x = sum * 0x5851f42d4c957f2du - x;
    }
    printf("%ld\n", (int64_t)sum);
}
