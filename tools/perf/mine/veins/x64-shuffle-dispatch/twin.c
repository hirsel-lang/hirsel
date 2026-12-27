#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef uint8_t bytes __attribute__((vector_size(16)));

__attribute__((target_clones("ssse3","default")))
static uint64_t run(uint64_t n) {
    bytes x = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16};
    const bytes add = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16};
    for (uint64_t i = 0; i < n; i++) {
        x = __builtin_shufflevector(x,x,0,8,1,9,2,10,3,11,4,12,5,13,6,14,7,15);
        x += add;
    }
    uint64_t sum = 0;
    for (int i = 0; i < 16; i++) sum = sum * 31 + x[i];
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    printf("%lu\n", (unsigned long)run(strtoull(argv[1], 0, 10)));
}
