// Serial CSR adaptation of GAP bfs.cc, pr.cc, tc.cc and builder.h.
struct Search {
    Words depth, queue;
    std::vector<uint64_t> front, next;
    explicit Search(size_t n) : depth(n), queue(n), front((n + 63) / 64), next(front.size()) {}
};

inline void mark(std::vector<uint64_t> &bits, size_t i) {
    bits[i >> 6] |= uint64_t(1) << (i & 63);
}

inline bool present(const std::vector<uint64_t> &bits, size_t i) {
    return bits[i >> 6] & (uint64_t(1) << (i & 63));
}

static void bfs(const Matrix &a, Word source, Search &s) {
    const size_t n = a.n();
    std::fill(s.depth.begin(), s.depth.end(), UINT32_MAX);
    s.depth[source] = 0;
    s.queue[0] = source;
    Word level = 0;
    size_t first = 0, limit = 1, remaining = a.col.size(), scout = a.degree(source);
    while (first < limit) {
        if (scout <= remaining / 15) {
            remaining -= scout;
            ++level;
            scout = 0;
            size_t tail = limit;
            for (size_t head = first; head < limit; ++head) {
                size_t u = s.queue[head];
                for (size_t k = a.row[u]; k < a.row[u + 1]; ++k) {
                    Word v = a.col[k];
                    if (s.depth[v] == UINT32_MAX) {
                        s.depth[v] = level;
                        s.queue[tail++] = v;
                        scout += a.degree(v);
                    }
                }
            }
            first = limit;
            limit = tail;
        } else {
            std::fill(s.front.begin(), s.front.end(), 0);
            for (size_t k = first; k < limit; ++k) mark(s.front, s.queue[k]);
            size_t awake = limit - first, previous;
            do {
                previous = awake;
                ++level;
                std::fill(s.next.begin(), s.next.end(), 0);
                awake = 0;
                for (size_t u = 0; u < n; ++u) {
                    if (s.depth[u] != UINT32_MAX) continue;
                    for (size_t k = a.row[u]; k < a.row[u + 1]; ++k) {
                        if (present(s.front, a.col[k])) {
                            s.depth[u] = level;
                            mark(s.next, u);
                            ++awake;
                            break;
                        }
                    }
                }
                s.front.swap(s.next);
            } while (awake >= previous || awake > n / 18);
            first = limit = 0;
            for (size_t u = 0; u < n; ++u)
                if (present(s.front, u)) s.queue[limit++] = u;
            scout = 1;
        }
    }
}

static uint64_t triangles(const Matrix &a) {
    uint64_t count = 0;
    for (size_t u = 0; u < a.n(); ++u) {
        for (size_t k = a.row[u]; k < a.row[u + 1]; ++k) {
            size_t v = a.col[k];
            if (v >= u) break;
            size_t i = a.row[u], j = a.row[v], end = a.row[v + 1];
            while (i < k && j < end) {
                Word left = a.col[i], right = a.col[j];
                if (left < right) ++i;
                else if (right < left) ++j;
                else { ++count; ++i; ++j; }
            }
        }
    }
    return count;
}

static void scatter(const Words &src, const Words &dst, Words &row, Words &cursor, Words &col) {
    std::fill(row.begin(), row.end(), 0);
    for (Word u : src) ++row[u + 1];
    for (size_t u = 0; u < cursor.size(); ++u) {
        cursor[u] = row[u];
        row[u + 1] += row[u];
    }
    for (size_t k = 0; k < src.size(); ++k) col[cursor[src[k]]++] = dst[k];
}

static void spmv(const Matrix &a, const Words &x, Words &y) {
    for (size_t u = 0; u < y.size(); ++u) {
        Word sum = 0;
        for (size_t k = a.row[u]; k < a.row[u + 1]; ++k)
            sum += a.val[k] * x[a.col[k]];
        y[u] = sum;
    }
}

static void pagerank(const Matrix &a, const Reals &degree, Reals &rank, Reals &outgoing) {
    double initial = 1.0 / rank.size(), base = (1.0 - 0.85) * initial;
    std::fill(rank.begin(), rank.end(), initial);
    for (unsigned step = 0; step < steps; ++step) {
        for (size_t v = 0; v < rank.size(); ++v) outgoing[v] = rank[v] / degree[v];
        for (size_t u = 0; u < rank.size(); ++u) {
            double total = 0;
            for (size_t k = a.row[u]; k < a.row[u + 1]; ++k)
                total += outgoing[a.col[k]];
            rank[u] = base + 0.85 * total;
        }
    }
}
