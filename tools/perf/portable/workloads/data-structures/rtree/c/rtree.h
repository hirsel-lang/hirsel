#ifndef RTREE_H
#define RTREE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct rtree rtree;

rtree *rtree_new(void);                   /* new empty tree */
void   rtree_free(rtree *t);              /* release all memory */

void   rtree_insert(rtree *t, int32_t x0, int32_t y0, int32_t x1, int32_t y1, int32_t id);
bool   rtree_remove(rtree *t, int32_t x0, int32_t y0, int32_t x1, int32_t y1, int32_t id);
size_t rtree_search(const rtree *t, int32_t x0, int32_t y0, int32_t x1, int32_t y1,
                    int32_t *out_ids, size_t cap);
size_t rtree_nearest(rtree *t, int32_t x, int32_t y, size_t k, int32_t *out_ids);
size_t rtree_len(const rtree *t);
size_t rtree_height(const rtree *t);
size_t rtree_node_count(const rtree *t);

#endif /* RTREE_H */
