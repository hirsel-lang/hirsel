#ifndef UNIONFIND_H
#define UNIONFIND_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct unionfind unionfind;

unionfind *uf_new(uint32_t n);
void       uf_free(unionfind *uf);

uint32_t uf_find(unionfind *uf, uint32_t x);
bool     uf_union(unionfind *uf, uint32_t a, uint32_t b);
bool     uf_connected(unionfind *uf, uint32_t a, uint32_t b);
uint32_t uf_set_size(unionfind *uf, uint32_t x);
uint32_t uf_sets(const unionfind *uf);
uint32_t uf_len(const unionfind *uf);
uint32_t uf_parent(const unionfind *uf, uint32_t x);

#endif /* UNIONFIND_H */
