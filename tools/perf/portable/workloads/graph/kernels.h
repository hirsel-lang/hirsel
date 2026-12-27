// The algorithms of hirsel-lang/graph with the same results, order and tie-breaking.
#include <algorithm>
#include <cstdint>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

using Word = uint32_t;
using Wide = uint64_t;
constexpr Wide MAX = ~Wide(0);
struct Edge { Wide from, to, weight; };
struct Graph {
    std::vector<Word> offsets, to;
    std::vector<Wide> weight;
    Wide heaviest = 0;
    size_t n() const { return offsets.size() - 1; }
};
struct Path { Wide cost; std::vector<Wide> vertices; };
struct Components { Wide count; std::vector<Wide> of; };
struct Arc { Wide ends, weight; };

static void refuse(const char *why) { throw std::runtime_error(why); }

static void order_parallel(Graph &g) {
    for (size_t v = 0; v < g.n(); ++v)
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end;) {
            size_t j = i + 1;
            while (j < end && g.to[j] == g.to[i]) ++j;
            if (j - i > 1) std::sort(g.weight.begin() + i, g.weight.begin() + j);
            i = j;
        }
}

// Stable radix passes over both endpoints with digits of at most 11 bits.
static Graph build(size_t n, const std::vector<Edge> &edges, bool both) {
    if (n > UINT32_MAX) refuse("vertices");
    size_t m = edges.size();
    if (m > UINT32_MAX) refuse("arcs");
    const unsigned bits = 64 - __builtin_clzll(n | 1);
    const unsigned digits = (bits + 10) / 11, width = (bits + digits - 1) / digits;
    const size_t radix = size_t(1) << width, half = digits * radix;
    const Wide mask = radix - 1;
    std::vector<Word> counts(2 * half);
    Graph g;
    for (const Edge &e : edges) {
        if (e.from >= n || e.to >= n) refuse("vertex");
        const bool mirrored = both && e.from != e.to;
        if (mirrored && ++m > UINT32_MAX) refuse("arcs");
        g.heaviest = std::max(g.heaviest, e.weight);
        for (unsigned d = 0; d < digits; ++d) {
            ++counts[d * radix + (e.to >> width * d & mask)];
            if (mirrored || !both) ++counts[half + d * radix + (e.from >> width * d & mask)];
        }
    }
    if (both)
        for (size_t i = 0; i < half; ++i) counts[i] = counts[half + i] = counts[i] + counts[half + i];
    for (unsigned d = 0; d < 2 * digits; ++d) {
        Word sum = 0;
        for (size_t i = d * radix; i < (d + 1) * radix; ++i) {
            const Word count = counts[i];
            counts[i] = sum;
            sum += count;
        }
    }
    std::vector<Arc> arcs(m), sorted(m);
    Word *at = counts.data();
    for (const Edge &e : edges) {
        arcs[at[e.to & mask]++] = {e.from << 32 | e.to, e.weight};
        if (both && e.from != e.to) arcs[at[e.from & mask]++] = {e.to << 32 | e.from, e.weight};
    }
    for (unsigned d = 1; d < 2 * digits; ++d) {
        at += radix;
        const unsigned shift = d < digits ? d * width : 32 + (d - digits) * width;
        for (const Arc &arc : arcs) sorted[at[arc.ends >> shift & mask]++] = arc;
        arcs.swap(sorted);
    }
    g.offsets.resize(n + 1);
    g.to.resize(m);
    g.weight.resize(m);
    bool parallel = false;
    Wide last = MAX;
    size_t row = 0;
    for (size_t i = 0; i < m; ++i) {
        const Wide ends = arcs[i].ends;
        while (row <= ends >> 32) g.offsets[row++] = i;
        parallel |= ends == last;
        last = ends;
        g.to[i] = ends;
        g.weight[i] = arcs[i].weight;
    }
    while (row <= n) g.offsets[row++] = m;
    if (parallel) order_parallel(g);
    return g;
}

// The first vertex to reach each one, or n. Stops once the target has one.
static std::vector<Word> search(const Graph &g, Word source, Word target) {
    const Word n = g.n();
    std::vector<Word> previous(n, n), queue(n);
    previous[source] = source;
    if (source == target) return previous;
    queue[0] = source;
    for (size_t head = 0, tail = 1; head < tail; ++head) {
        const Word v = queue[head];
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            const Word w = g.to[i];
            if (previous[w] == n) {
                previous[w] = v;
                if (w == target) return previous;
                queue[tail++] = w;
            }
        }
    }
    return previous;
}

static bool reachable(const Graph &g, Word source, Word target) {
    return search(g, source, target)[target] != g.n();
}

static std::vector<Wide> walk(const std::vector<Word> &previous, Word v) {
    std::vector<Wide> out{v};
    while (previous[v] != v) out.push_back(v = previous[v]);
    std::reverse(out.begin(), out.end());
    return out;
}

static std::optional<Path> hops(const Graph &g, Word source, Word target) {
    const auto previous = search(g, source, target);
    if (previous[target] == g.n()) return {};
    auto vertices = walk(previous, target);
    const Wide cost = vertices.size() - 1;
    return Path{cost, std::move(vertices)};
}

// A four-way heap of distinct keys.
template<class K>
struct Heap {
    std::vector<K> keys;
    void push(K key) {
        size_t i = keys.size();
        keys.push_back(key);
        while (i) {
            const size_t above = (i - 1) / 4;
            if (!(key < keys[above])) break;
            keys[i] = keys[above];
            i = above;
        }
        keys[i] = key;
    }
    K pop() {
        const K least = keys[0], key = keys.back();
        keys.pop_back();
        const size_t n = keys.size();
        if (!n) return least;
        size_t i = 0;
        for (;;) {
            const size_t child = 4 * i + 1;
            size_t best = child;
            if (child + 3 < n) {
                const size_t a = child + (keys[child + 1] < keys[child]);
                const size_t b = child + 2 + (keys[child + 3] < keys[child + 2]);
                best = keys[b] < keys[a] ? b : a;
            } else {
                if (child >= n) break;
                for (size_t j = child + 1; j < n; ++j)
                    if (keys[j] < keys[best]) best = j;
            }
            if (!(keys[best] < key)) break;
            keys[i] = keys[best];
            i = best;
        }
        keys[i] = key;
        return least;
    }
};

struct Packed {
    using Key = Wide;
    unsigned bits;
    Key pack(Wide cost, Wide v) const { return cost << bits | v; }
    std::pair<Wide, Wide> unpack(Key key) const { return {key >> bits, key & ((Wide(1) << bits) - 1)}; }
};

struct Pair {
    using Key = std::pair<Wide, Wide>;
    Key pack(Wide cost, Wide v) const { return {cost, v}; }
    Key unpack(Key key) const { return key; }
};

template<class Form>
static std::optional<Path> settle(const Graph &g, Word source, Word target, Form form) {
    const Word n = g.n();
    std::vector<Word> previous(n, n);
    std::vector<Wide> distance(n, MAX);
    Heap<typename Form::Key> open;
    previous[source] = source;
    distance[source] = 0;
    open.push(form.pack(0, source));
    bool overflow = false;
    while (!open.keys.empty()) {
        const auto [cost, v] = form.unpack(open.pop());
        if (cost != distance[v]) continue;
        if (v == target) return Path{cost, walk(previous, v)};
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            const Word w = g.to[i];
            const Wide weight = g.weight[i];
            if (weight > MAX - cost) {
                overflow = true;
                continue;
            }
            const Wide candidate = cost + weight;
            if (candidate < distance[w] || previous[w] == n) {
                previous[w] = v;
                distance[w] = candidate;
                open.push(form.pack(candidate, w));
            }
        }
    }
    if (overflow && reachable(g, source, target)) refuse("distance");
    return {};
}

static std::optional<Path> dijkstra(const Graph &g, Word source, Word target) {
    const Wide n = g.n();
    const unsigned bits = 64 - __builtin_clzll(n);
    if (g.heaviest <= (MAX >> bits) / n) return settle(g, source, target, Packed{bits});
    return settle(g, source, target, Pair{});
}

// Tarjan with one word per vertex. Open vertices hold low links counting up from 1 and closed
// ones hold n less their component, which stays above every open link.
static Components strong(const Graph &g) {
    const Word n = g.n();
    std::vector<Word> low(n), stack;
    struct Frame { Word v, next, low; bool root; };
    std::vector<Frame> frames;
    Word index = 1, count = 0;
    for (Word r = 0; r < n; ++r) {
        if (low[r]) continue;
        Word v = r, next = g.offsets[r], mine = index++;
        bool root = true;
        low[v] = mine;
        for (;;) {
            const Word end = g.offsets[v + 1];
            bool down = false;
            while (next < end) {
                const Word w = g.to[next], link = low[w];
                if (!link) { down = true; break; }
                ++next;
                if (link < mine) { mine = link; root = false; }
            }
            if (down) {
                const Word w = g.to[next];
                frames.push_back({v, next + 1, mine, root});
                v = w; next = g.offsets[w]; mine = index++; root = true;
                low[v] = mine;
                continue;
            }
            if (root) {
                const Word label = n - count;
                ++count; --index;
                while (!stack.empty() && low[stack.back()] >= mine) { low[stack.back()] = label; stack.pop_back(); --index; }
                low[v] = label;
                mine = label;
            } else {
                low[v] = mine;
                stack.push_back(v);
            }
            if (frames.empty()) break;
            const Frame f = frames.back();
            frames.pop_back();
            v = f.v; next = f.next; root = f.root;
            if (mine < f.low) root = false; else mine = f.low;
        }
    }
    Components out{count, std::vector<Wide>(n)};
    for (size_t v = 0; v < n; ++v) out.of[v] = n - low[v];
    return out;
}

// Rem's union-find. A parent never exceeds its child, so each root is the least of its set.
static Components weak(const Graph &g, bool both) {
    const Word n = g.n();
    std::vector<Word> parent(n);
    for (Word v = 0; v < n; ++v) parent[v] = v;
    for (Word v = 0; v < n; ++v)
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            Word a = v, b = g.to[i];
            if (both && b > a) break;
            while (parent[a] != parent[b]) {
                if (parent[a] < parent[b]) std::swap(a, b);
                const Word above = parent[a];
                parent[a] = parent[b];
                if (above == a) break;
                a = above;
            }
        }
    Components out{0, std::vector<Wide>(n)};
    for (Word v = 0; v < n; ++v) out.of[v] = parent[v] == v ? out.count++ : out.of[parent[v]];
    return out;
}

// The ready set is a complete tree of 64-way bitmaps, so its least member takes one step per level.
static std::optional<std::vector<Wide>> topological(const Graph &g) {
    const Word n = g.n();
    std::vector<Word> incoming(n);
    for (Word w : g.to) ++incoming[w];
    size_t leaves = 0;
    for (Wide width = 1; width * 64 < n; width *= 64) leaves += width;
    std::vector<Wide> bits(leaves + n / 64 + 1);
    auto insert = [&](size_t v) {
        for (size_t word = leaves + v / 64, bit = v % 64;; bit = (word - 1) % 64, word = (word - 1) / 64) {
            const Wide old = bits[word];
            bits[word] = old | Wide(1) << bit;
            if (old || !word) return;
        }
    };
    for (Word v = 0; v < n; ++v)
        if (!incoming[v]) insert(v);
    std::vector<Wide> out;
    out.reserve(n);
    while (bits[0]) {
        size_t word = 0;
        while (word < leaves) word = 64 * word + 1 + __builtin_ctzll(bits[word]);
        const size_t v = 64 * (word - leaves) + __builtin_ctzll(bits[word]);
        while (!(bits[word] &= bits[word] - 1) && word) word = (word - 1) / 64;
        out.push_back(v);
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i)
            if (!--incoming[g.to[i]]) insert(g.to[i]);
    }
    if (out.size() != n) return {};
    return out;
}
