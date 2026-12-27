#ifndef RBTREE_H
#define RBTREE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct rbtree rbtree;

rbtree *rbtree_new(void);                 /* new empty tree */
void   rbtree_free(rbtree *t);            /* release all memory */

bool   rbtree_insert(rbtree *t, int64_t key, int64_t value);
bool   rbtree_get(const rbtree *t, int64_t key, int64_t *value);
bool   rbtree_remove(rbtree *t, int64_t key);
size_t rbtree_range(const rbtree *t, int64_t lo, int64_t hi,
                    int64_t *out_keys, int64_t *out_vals, size_t limit);
size_t rbtree_len(const rbtree *t);
size_t rbtree_height(const rbtree *t);

#endif /* RBTREE_H */
