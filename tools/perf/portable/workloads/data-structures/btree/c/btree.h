#ifndef BTREE_H
#define BTREE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct btree btree;

btree *btree_new(void);                 /* new empty tree */
void   btree_free(btree *t);            /* release all memory */

bool   btree_insert(btree *t, int64_t key, int64_t value);
bool   btree_get(const btree *t, int64_t key, int64_t *value);
bool   btree_remove(btree *t, int64_t key);
size_t btree_range(const btree *t, int64_t lo, int64_t hi,
                   int64_t *out_keys, int64_t *out_vals, size_t limit);
size_t btree_len(const btree *t);
size_t btree_height(const btree *t);

#endif /* BTREE_H */
