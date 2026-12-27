#ifndef SKIPLIST_H
#define SKIPLIST_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct skiplist skiplist;

skiplist *skiplist_new(void);              /* new empty list */
void   skiplist_free(skiplist *t);         /* release all memory */

bool   skiplist_insert(skiplist *t, int64_t key, int64_t value);
bool   skiplist_get(const skiplist *t, int64_t key, int64_t *value);
bool   skiplist_remove(skiplist *t, int64_t key);
size_t skiplist_range(const skiplist *t, int64_t lo, int64_t hi,
                      int64_t *out_keys, int64_t *out_vals, size_t limit);
size_t skiplist_len(const skiplist *t);
size_t skiplist_height(const skiplist *t);
size_t skiplist_level_count(const skiplist *t, size_t level);

#endif /* SKIPLIST_H */
