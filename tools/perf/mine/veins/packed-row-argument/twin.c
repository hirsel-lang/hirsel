#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint8_t kind, flags; uint16_t count; uint32_t low, high, next; } Node;
static __attribute__((noinline)) uint32_t walk(const Node *nodes, uint64_t len, Node node, uint64_t left, uint32_t x) {
    uint32_t y = ((x ^ node.low) + node.high) ^ node.count;
    if (!left) return y;
    if ((node.next & 1023) >= len) abort();
    return walk(nodes, len, nodes[node.next & 1023], left - 1, y) ^ node.flags;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = (uint64_t)argc * 512;
    Node *nodes = malloc(len * sizeof(Node));
    uint32_t x = 1;
    for (uint32_t i = 0; i < 1024; i++) nodes[i] = (Node){i, i, i, i, i * 13, i * 5 + 1};
    for (uint64_t i = 0; i < n; i++) x = walk(nodes, len, nodes[x & 1023], 40, x);
    printf("%u\n", x);
}
