#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

typedef uint8_t bytes __attribute__((vector_size(16)));

__attribute__((target_clones("ssse3","default")))
static int run(uint64_t n) {
    bytes x = {1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1};
    const bytes add = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16};
    for (uint64_t i = 0; i < n; i++) {
        x = __builtin_shufflevector(x,x,0,8,1,9,2,10,3,11,4,12,5,13,6,14,7,15);
        x += add;
    }
    return _mm_movemask_epi8((__m128i)x);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    printf("%d\n", run(strtoull(argv[1], 0, 10)));
}
