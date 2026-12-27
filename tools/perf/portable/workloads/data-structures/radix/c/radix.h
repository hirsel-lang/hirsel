#ifndef RADIX_H
#define RADIX_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct radix radix;

radix *radix_new(void);
void   radix_free(radix *t);

bool   radix_insert(radix *t, const uint8_t *key, size_t len, int64_t value);
bool   radix_get(const radix *t, const uint8_t *key, size_t len, int64_t *value);
bool   radix_remove(radix *t, const uint8_t *key, size_t len);
bool   radix_longest_prefix(const radix *t, const uint8_t *key, size_t len,
                            size_t *match_len, int64_t *value);
size_t radix_prefix_count(const radix *t, const uint8_t *prefix, size_t len);
size_t radix_prefix_values(const radix *t, const uint8_t *prefix, size_t len,
                           int64_t *out_values, size_t limit);
size_t radix_len(const radix *t);
size_t radix_node_count(const radix *t);
size_t radix_height(const radix *t);

#endif
