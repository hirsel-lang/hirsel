#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int c, char **v) {
    uint64_t rounds = strtoull(v[1], 0, 10); int64_t sum = 0;
    int32_t lanes[8] = {-70001, 5003, -911, 40009, -13, 65537, -300007, 21};
    for (uint64_t round = 0; round < rounds; round++) {
        uint64_t at = round % 8;
        int32_t mixed = (int32_t)((uint32_t)(lanes[at] / 256) - (uint32_t)lanes[(at + 3) % 8]);
        lanes[at] = (int32_t)((uint32_t)mixed * 31u + 77u);
    }
    for (int i = 0; i < 8; i++)
        sum = (int64_t)((uint64_t)sum * 31 + (uint64_t)(int64_t)lanes[i]);
    printf("%lld\n", (long long)sum);
}
