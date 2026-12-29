#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t count = strtoull(argv[1], NULL, 10);
    static const uint64_t scales[4] = {100000, 1000, 10, 1};
    uint64_t x = UINT64_C(0x9e3779b97f4a7c15);
    uint64_t sum = 0;
    for (uint64_t i = 0; i < count; ++i) {
        uint64_t n = ((x & UINT64_C(0x00000fffffffffff)) | 1ULL) * scales[i & 3];
        uint64_t places = 0;
        if (n % 10000 == 0) { n /= 10000; places += 4; }
        if (n % 100 == 0) { n /= 100; places += 2; }
        if (n % 10 == 0) { n /= 10; places += 1; }
        sum += n ^ places;
        x = x * UINT64_C(6364136223846793005) + 1ULL;
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
