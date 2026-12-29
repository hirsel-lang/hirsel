#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), node = 1, sum = 1729;
    const double cuts[8] = {1, 3, 5, 2, 8, 6, 7, 4};
    for (uint64_t i = 0; i < n; i++) {
        uint64_t second = cuts[sum & 7] >= cuts[node & 7];
        node = 2 * node + second;
        sum = ((sum << 7) | (sum >> 57)) ^ node;
    }
    printf("%lu %lu\n", node, sum);
}
