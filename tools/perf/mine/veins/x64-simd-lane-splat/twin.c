#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef uint32_t lanes __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    const lanes step = {2654435761u, 2246822519u, 3266489917u, 668265263u};
    lanes x = {1, 2, 3, 4};
    for (uint64_t i = 0; i < n; i++) {
        lanes low = __builtin_shufflevector(x, x, 1, 1, 1, 1);
        lanes high = __builtin_shufflevector(x, x, 2, 2, 2, 2);
        x = ((x + step) ^ low) + high;
    }
    for (int k = 0; k < 4; k++) sum = sum * 31 + x[k];
    printf("%lu\n", (unsigned long)sum);
}
