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

// One end of a two-ended search, with its vertices in the order found.
struct Side {
    std::vector<uint8_t> seen;
    std::vector<Word> marks, queue;
    size_t start = 0;
    Side(Word n, Word root, Word mark) : seen(n), marks(n) {
        queue.reserve(n);
        queue.push_back(root);
        seen[root] = 1;
        marks[root] = mark;
    }
    size_t level() const { return queue.size() - start; }
};

// Adds the next level. The source side has no depth: it marks a vertex with the first one to find
// it, plus 1, and stops where the sides meet.
static bool expand(const Graph &g, bool both, Side &near, const Side &far, Word goal, Word depth) {
    const size_t begin = near.start, stop = near.queue.size();
    near.start = stop;
    bool met = false;
    for (size_t head = begin; head < stop; ++head) {
        if (head + 16 < stop) {
            __builtin_prefetch(&g.offsets[near.queue[head + 16]]);
            __builtin_prefetch(g.to.data() + g.offsets[near.queue[head + 8]]);
        }
        const Word v = near.queue[head], mark = depth ? depth : v + 1;
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            const Word w = g.to[i];
            if (near.seen[w]) continue;
            near.seen[w] = 1;
            near.marks[w] = mark;
            near.queue.push_back(w);
            if (w == goal || (both && far.seen[w])) {
                if (!depth) return true;
                met = true;
            }
        }
    }
    return met;
}

// The first shortest path in the order of its vertices.
static std::optional<std::vector<Wide>> route(const Graph &g, bool both, Word source, Word target) {
    if (source == target) return std::vector<Wide>{source};
    Side front(g.n(), source, source + 1), back(g.n(), target, 1);
    for (Word depth = 1;;) {
        if (!front.level() || !back.level()) return {};
        if (!both || front.level() <= back.level()) {
            if (expand(g, both, front, back, target, 0)) break;
        } else if (expand(g, both, back, front, source, ++depth)) {
            break;
        }
    }
    size_t at = front.start;
    while (!back.seen[front.queue[at]]) ++at;
    Word v = front.queue[at];
    std::vector<Wide> out{v};
    while (v != source) out.push_back(v = front.marks[v] - 1);
    std::reverse(out.begin(), out.end());
    v = front.queue[at];
    for (Word left = back.marks[v]; --left;) {
        size_t i = g.offsets[v];
        while (back.marks[g.to[i]] != left) ++i;
        out.push_back(v = g.to[i]);
    }
    return out;
}

static bool reachable(const Graph &g, bool both, Word source, Word target) {
    return route(g, both, source, target).has_value();
}

static std::optional<Path> hops(const Graph &g, bool both, Word source, Word target) {
    auto vertices = route(g, both, source, target);
    if (!vertices) return {};
    const Wide cost = vertices->size() - 1;
    return Path{cost, std::move(*vertices)};
}

// A complete tree of 64-way bitmaps that remembers the leaf with its least member.
struct IdSet {
    size_t leaves = 0, first = SIZE_MAX;
    std::vector<Wide> words;
    explicit IdSet(size_t n) {
        for (Wide width = 1; width * 64 < n; width *= 64) leaves += width;
        words.resize(leaves + n / 64 + 1);
    }
    bool empty() const { return first == SIZE_MAX; }
    void insert(size_t id) {
        size_t word = leaves + id / 64, bit = id % 64;
        first = std::min(first, word);
        for (;; bit = (word - 1) % 64, word = (word - 1) / 64) {
            const Wide old = words[word];
            words[word] = old | Wide(1) << bit;
            if (old || !word) return;
        }
    }
    size_t take_least() {
        size_t word = first;
        const size_t least = 64 * (word - leaves) + __builtin_ctzll(words[word]);
        if (words[word] &= words[word] - 1) return least;
        while (!words[word] && word) {
            word = (word - 1) / 64;
            words[word] &= words[word] - 1;
        }
        if (!words[word]) {
            first = SIZE_MAX;
            return least;
        }
        while (word < leaves) word = 64 * word + 1 + __builtin_ctzll(words[word]);
        first = word;
        return least;
    }
};

// Vertices by cost, then ID. A cost above the least waits in the slot of the highest hexadecimal
// digit where the two differ.
struct Frontier {
    Wide cost = 0;
    IdSet open, waiting{256};
    std::vector<std::vector<Word>> slots;
    explicit Frontier(size_t n) : open(n) {}
    void add(Word v, Wide at) {
        const Wide apart = at ^ cost;
        if (!apart) return open.insert(v);
        const unsigned digit = (63 - __builtin_clzll(apart)) / 4;
        const size_t slot = 16 * digit + (at >> 4 * digit & 15);
        if (slot >= slots.size()) slots.resize(slot + 1);
        if (slots[slot].empty()) waiting.insert(slot);
        slots[slot].push_back(v);
    }
    std::optional<Word> take_nearest(const Graph &g, const std::vector<Wide> &distance) {
        while (open.empty()) {
            if (waiting.empty()) return {};
            const size_t slot = waiting.take_least();
            const unsigned shift = slot / 16 * 4;
            cost = ((cost >> shift & ~Wide(15)) | slot % 16) << shift;
            const size_t count = slots[slot].size();
            for (size_t i = 0; i < count; ++i) {
                if (i + 16 < count) __builtin_prefetch(&distance[slots[slot][i + 16]]);
                const Word v = slots[slot][i];
                if (distance[v] < cost) continue;
                __builtin_prefetch(&g.offsets[v]);
                add(v, distance[v]);
            }
            slots[slot].clear();
        }
        return open.take_least();
    }
};

static std::vector<Wide> walk(const std::vector<Word> &previous, Word v) {
    std::vector<Wide> out{v};
    while (previous[v] != v) out.push_back(v = previous[v]);
    std::reverse(out.begin(), out.end());
    return out;
}

static std::optional<Path> dijkstra(const Graph &g, bool both, Word source, Word target) {
    const Word n = g.n();
    std::vector<Word> previous(n, n);
    std::vector<Wide> distance(n, MAX);
    previous[source] = source;
    distance[source] = 0;
    Frontier frontier(n);
    frontier.open.insert(source);
    bool overflow = false;
    while (const auto nearest = frontier.take_nearest(g, distance)) {
        const Word v = *nearest;
        const Wide cost = frontier.cost;
        if (v == target) return Path{cost, walk(previous, v)};
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            const Word w = g.to[i];
            const Wide weight = g.weight[i];
            if (weight > MAX - cost) {
                overflow = true;
                continue;
            }
            const Wide candidate = cost + weight;
            if (candidate < distance[w] || (candidate == MAX && previous[w] == n)) {
                previous[w] = v;
                distance[w] = candidate;
                frontier.add(w, candidate);
            }
        }
    }
    if (overflow && reachable(g, both, source, target)) refuse("distance");
    return {};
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

static std::optional<std::vector<Wide>> topological(const Graph &g) {
    const Word n = g.n();
    std::vector<Word> incoming(n);
    for (Word w : g.to) ++incoming[w];
    IdSet ready(n);
    for (Word v = 0; v < n; ++v)
        if (!incoming[v]) ready.insert(v);
    std::vector<Wide> out;
    out.reserve(n);
    while (!ready.empty()) {
        const size_t v = ready.take_least();
        out.push_back(v);
        for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
            const Word w = g.to[i];
            if (!--incoming[w]) {
                __builtin_prefetch(&g.offsets[w]);
                ready.insert(w);
            }
        }
    }
    if (out.size() != n) return {};
    return out;
}
