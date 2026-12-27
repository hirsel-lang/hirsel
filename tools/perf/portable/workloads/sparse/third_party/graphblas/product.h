// Serial row-oriented adaptation of SuiteSparse:GraphBLAS saxpy3, no mask.
// SuiteSparse:GraphBLAS, Timothy A. Davis, (c) 2017-2025, All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

static Matrix dense_product(const Matrix &a, const Matrix &b) {
    const size_t n = a.n();
    Matrix c;
    c.row.resize(n + 1);
    Words seen(n);
    Word total = 0;
    for (size_t u = 0; u < n; ++u) {
        const Word stamp = u + 1;
        for (size_t p = a.row[u]; p < a.row[u + 1]; ++p) {
            size_t k = a.col[p];
            for (size_t q = b.row[k]; q < b.row[k + 1]; ++q) {
                Word j = b.col[q];
                if (seen[j] != stamp) {
                    seen[j] = stamp;
                    ++total;
                }
            }
        }
        c.row[u + 1] = total;
    }
    c.col.resize(total);
    c.val.resize(total);
    Words sum(n);
    for (size_t u = 0; u < n; ++u) {
        const Word stamp = n + u + 1;
        size_t dest = c.row[u];
        for (size_t p = a.row[u]; p < a.row[u + 1]; ++p) {
            size_t k = a.col[p];
            Word left = a.val[p];
            for (size_t q = b.row[k]; q < b.row[k + 1]; ++q) {
                Word j = b.col[q], term = left * b.val[q];
                if (seen[j] == stamp) sum[j] += term;
                else {
                    seen[j] = stamp;
                    sum[j] = term;
                    c.col[dest++] = j;
                }
            }
        }
        for (size_t i = c.row[u]; i < dest; ++i) c.val[i] = sum[c.col[i]];
    }
    return c;
}

inline size_t locate(const std::vector<uint64_t> &keys, size_t mask, uint64_t stamp, Word j) {
    size_t h = (j * 2654435761u) & mask;
    while (keys[h] >= stamp && keys[h] != (stamp | j)) h = (h + 1) & mask;
    return h;
}

static Matrix hash_product(const Matrix &a, const Matrix &b) {
    const size_t n = a.n();
    std::vector<size_t> masks;
    masks.reserve(n);
    size_t capacity = 1;
    for (size_t u = 0; u < n; ++u) {
        size_t paths = 0;
        for (size_t p = a.row[u]; p < a.row[u + 1]; ++p) paths += b.degree(a.col[p]);
        const size_t bound = std::min(n, paths);
        const size_t size = bound ? 1ull << (64 - __builtin_clzll(bound)) : 1;
        masks.push_back(size - 1);
        capacity = std::max(capacity, size);
    }
    Matrix c;
    c.row.resize(n + 1);
    std::vector<uint64_t> keys(capacity);
    Word total = 0;
    for (size_t u = 0; u < n; ++u) {
        uint64_t stamp = (u + 1) << 32;
        size_t mask = masks[u];
        for (size_t p = a.row[u]; p < a.row[u + 1]; ++p) {
            size_t k = a.col[p];
            for (size_t q = b.row[k]; q < b.row[k + 1]; ++q) {
                Word j = b.col[q];
                size_t h = locate(keys, mask, stamp, j);
                if (keys[h] < stamp) {
                    keys[h] = stamp | j;
                    ++total;
                }
            }
        }
        c.row[u + 1] = total;
    }
    c.col.resize(total);
    c.val.resize(total);
    Words slots(capacity);
    for (size_t u = 0; u < n; ++u) {
        uint64_t stamp = (n + u + 1) << 32;
        size_t mask = masks[u];
        Word dest = c.row[u];
        for (size_t p = a.row[u]; p < a.row[u + 1]; ++p) {
            size_t k = a.col[p];
            Word left = a.val[p];
            for (size_t q = b.row[k]; q < b.row[k + 1]; ++q) {
                Word j = b.col[q], term = left * b.val[q];
                size_t h = locate(keys, mask, stamp, j);
                if (keys[h] >= stamp) c.val[slots[h]] += term;
                else {
                    keys[h] = stamp | j;
                    slots[h] = dest;
                    c.col[dest] = j;
                    c.val[dest++] = term;
                }
            }
        }
    }
    return c;
}
