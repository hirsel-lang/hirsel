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

// A vertex and the position in the queue of the first vertex with an arc to it.
struct Found { Word vertex, from; };

// One end of a search, with its vertices in the order found. The last level starts at start. The
// source side marks a vertex with 1, 2 or 3 as its depth goes round, the target side with 4, 8 or 12.
struct Side {
    std::vector<Found> queue;
    size_t start = 0, depth = 0;
    unsigned unit;
    Side(Word root, size_t room, unsigned unit) : unit(unit) {
        queue.reserve(room);
        if (room) queue.push_back({root, 0});
    }
    size_t level() const { return queue.size() - start; }
    uint8_t mark(size_t at) const { return (at % 3 + 1) * unit; }
};

// Adds levels until one is empty or wider than most, or the sides meet. The source side stops at
// the first meeting.
static bool expand(const Graph &g, std::vector<uint8_t> &seen, Side &near, size_t most) {
    const unsigned own = 3 * near.unit;
    for (bool met = false; !met;) {
        const size_t begin = near.start, stop = near.queue.size();
        if (begin == stop || stop - begin > most) return false;
        near.start = stop;
        const uint8_t mark = near.mark(++near.depth);
        const size_t warm = stop - begin > 1000 ? stop - 16 : 0;
        for (size_t head = begin; head < stop; ++head) {
            if (head < warm) {
                __builtin_prefetch(&g.offsets[near.queue[head + 16].vertex]);
                __builtin_prefetch(g.to.data() + g.offsets[near.queue[head + 8].vertex]);
            }
            const Word v = near.queue[head].vertex;
            for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
                const Word w = g.to[i];
                const uint8_t old = seen[w];
                if (old & own) continue;
                seen[w] = old | mark;
                near.queue.push_back({w, Word(head)});
                if (old) {
                    if (near.unit == 1) return true;
                    met = true;
                }
            }
        }
    }
    return true;
}

struct Meeting {
    std::vector<uint8_t> seen;
    Side front, back;
    bool met = false;
    Meeting(const Graph &g, bool both, Word source, Word target)
        : seen(g.n()), front(source, g.n(), 1), back(target, both ? g.n() : 0, 4) {
        seen[source] = front.mark(0);
        seen[target] = back.mark(0);
        while (!met && front.level() && (!both || back.level())) {
            const size_t ahead = front.level(), behind = back.level();
            met = !both             ? expand(g, seen, front, SIZE_MAX)
                : ahead <= behind ? expand(g, seen, front, behind)
                                  : expand(g, seen, back, ahead - 1);
        }
    }
};

static bool reachable(const Graph &g, bool both, Word source, Word target) {
    return source == target || Meeting(g, both, source, target).met;
}

// The first shortest path in the order of its vertices.
static std::optional<Path> hops(const Graph &g, bool both, Word source, Word target) {
    if (source == target) return Path{0, {source}};
    const Meeting m(g, both, source, target);
    if (!m.met) return {};
    size_t at = m.back.depth ? m.front.start : m.front.queue.size() - 1;
    while (m.seen[m.front.queue[at].vertex] < m.back.unit) ++at;
    Word v = m.front.queue[at].vertex;
    const Wide cost = m.front.depth + m.back.depth;
    std::vector<Wide> out(cost + 1, v);
    for (size_t depth = m.front.depth; depth--;) {
        at = m.front.queue[at].from;
        out[depth] = m.front.queue[at].vertex;
    }
    for (size_t depth = m.back.depth; depth--;) {
        size_t i = g.offsets[v];
        while ((m.seen[g.to[i]] & 12) != m.back.mark(depth)) ++i;
        out[cost - depth] = v = g.to[i];
    }
    return Path{cost, std::move(out)};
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

// Vertices by bucket, which is the cost less its low bits. A vertex waits in the slot of the
// highest hexadecimal digit where its bucket differs from the current one. A slot is a chain of
// blocks of 16 words: the end of the block before, then vertices.
struct Later {
    static constexpr Word LAST = ~Word(0);
    Wide bucket = 0;
    Wide filled[16] = {};
    Word ends[256] = {}, spare = LAST;
    std::vector<Word> blocks;
    Later() { blocks.reserve(256); }
    void wait(Word v, Wide at) {
        const unsigned digit = (63 - __builtin_clzll(at ^ bucket)) / 4, place = at >> 4 * digit & 15;
        filled[digit] |= Wide(1) << place;
        Word &end = ends[16 * digit + place];
        if (end % 16 == 0) {
            Word block = spare;
            if (block == LAST) {
                block = blocks.size();
                blocks.resize(block + 16);
            } else {
                spare = blocks[block];
            }
            blocks[block] = end;
            end = block + 1;
        }
        blocks[end++] = v;
    }
    // Replaces near with the least bucket, which may include vertices that have moved to an earlier one.
    bool advance(std::vector<Word> &near, const std::vector<Wide> &distance, unsigned shift) {
        near.clear();
        while (near.empty()) {
            unsigned digit = 0;
            while (!filled[digit]) if (++digit == 16) return false;
            const unsigned place = __builtin_ctzll(filled[digit]), low = 4 * digit;
            filled[digit] &= filled[digit] - 1;
            bucket = ((bucket >> low & ~Wide(15)) | place) << low;
            Word end = std::exchange(ends[16 * digit + place], 0);
            while (end) {
                const Word block = (end - 1) / 16 * 16;
                for (Word i = block + 1; i < end; ++i) {
                    const Word v = blocks[i];
                    const Wide at = digit ? distance[v] >> shift : bucket;
                    if (at == bucket) near.push_back(v);
                    else if (at > bucket) wait(v, at);
                }
                end = std::exchange(blocks[block], spare);
                spare = block;
            }
        }
        return true;
    }
};

// The low bits of a cost to leave out of its bucket, from up to 16 arcs, unless one weighs nothing.
static std::optional<unsigned> bucket_shift(const Graph &g) {
    const size_t arcs = g.to.size();
    size_t weights = 0, least = 64, degrees = 0, count = 0;
    for (size_t i = 0; i < arcs; i += arcs / 16 + 1, ++count) {
        if (!g.weight[i]) return {};
        const Word degree = g.offsets[g.to[i] + 1] - g.offsets[g.to[i]];
        const size_t bits = 64 - __builtin_clzll(g.weight[i]);
        weights += bits;
        least = std::min(least, bits);
        degrees += degree ? 32 - __builtin_clz(degree) : 0;
    }
    weights = std::min(weights, (least + 3) * count) + 2 * count;
    // A cost has 64 bits, and heavy arcs to vertices without arcs would leave out more.
    return weights > degrees ? std::min<size_t>((weights - degrees) / count, 63) : 0;
}

// Puts the vertices of a full bucket in order of ID, so that a scan reads memory from start to end.
// True if they all have one cost, so that they also settle in that order.
static bool sort_ids(std::vector<Word> &near, const std::vector<Wide> &distance) {
    std::vector<Wide> held(distance.size() / 64 + 1);
    for (const Word v : near) held[v / 64] |= Wide(1) << v % 64;
    const Wide cost = distance[near[0]];
    bool alike = true;
    near.clear();
    for (size_t i = 0; i < held.size(); ++i) {
        for (Wide left = held[i]; left; left &= left - 1) {
            const Word v = 64 * i + __builtin_ctzll(left);
            alike = alike && distance[v] == cost;
            near.push_back(v);
        }
    }
    return alike;
}

// Without a shift each bucket is one cost, and its vertices settle in order of ID. That is only
// needed for weights of zero: otherwise the predecessor is the one with the least cost and ID.
static std::optional<Path> search(const Graph &g, bool both, Word source, Word target, std::optional<unsigned> width) {
    const bool ordered = !width;
    const unsigned shift = width.value_or(0);
    const Word n = g.n();
    std::vector<Word> previous(n, n), near;
    std::vector<Wide> distance(n, MAX);
    previous[source] = source;
    distance[source] = 0;
    Later later;
    near.reserve(n);
    near.push_back(source);
    std::optional<IdSet> open;
    if (ordered) open.emplace(n);
    // How many vertices at the start of near settle in the order they have there. An ordered search
    // leaves both this and the place in near at zero, so its vertices always do.
    size_t alike = 0;
    bool overflow = false;
    size_t budget = 2 * g.to.size();
    do {
        alike = !ordered && near.size() > n / 32 + 1024 && sort_ids(near, distance) ? near.size() : 0;
        const Wide bucket = later.bucket;
        if (ordered) for (const Word v : near) open->insert(v);
        for (size_t head = 0;;) {
            Word v;
            if (ordered) {
                if (open->empty()) break;
                v = open->take_least();
            } else {
                if (head == near.size()) break;
                if (head + 8 < near.size()) {
                    __builtin_prefetch(&g.offsets[near[head + 8]]);
                    __builtin_prefetch(&distance[near[head + 8]]);
                    __builtin_prefetch(g.to.data() + g.offsets[near[head + 4]]);
                    __builtin_prefetch(g.weight.data() + g.offsets[near[head + 4]]);
                }
                v = near[head++];
            }
            const Wide cost = distance[v];
            if (cost >> shift < bucket) continue;
            const size_t degree = g.offsets[v + 1] - g.offsets[v];
            if (degree > budget) return search(g, both, source, target, {});
            budget -= degree;
            for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
                const Wide weight = g.weight[i], candidate = cost + weight;
                const Word w = g.to[i];
                const Wide best = distance[w];
                if (candidate > best) continue;
                if (candidate < cost) {
                    overflow = true;
                    continue;
                }
                if (candidate == best && (best != MAX || previous[w] != n)) {
                    if (head <= alike) continue;
                    const Word old = previous[w];
                    if (distance[old] > cost || (distance[old] == cost && old > v)) previous[w] = v;
                    continue;
                }
                if (!weight && !ordered) return search(g, both, source, target, {});
                previous[w] = v;
                distance[w] = candidate;
                const Wide next = candidate >> shift;
                if (next == bucket) {
                    if (ordered) open->insert(w);
                    else near.push_back(w);
                } else if (next != best >> shift || best == MAX) {
                    later.wait(w, next);
                }
            }
        }
        if (previous[target] != n && distance[target] >> shift <= bucket) {
            size_t count = 1;
            for (Word v = target; v != source; v = previous[v]) ++count;
            std::vector<Wide> out(count, source);
            for (Word v = target; v != source; v = previous[v]) out[--count] = v;
            return Path{distance[target], std::move(out)};
        }
    } while (later.advance(near, distance, shift));
    if (overflow && reachable(g, both, source, target)) refuse("distance");
    return {};
}

static std::optional<Path> dijkstra(const Graph &g, bool both, Word source, Word target) {
    if (source == target) return Path{0, {source}};
    return search(g, both, source, target, bucket_shift(g));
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

// Splice the higher parent into the other chain and return a vertex of the joined set.
static Wide join_parents(std::vector<Wide> &parent, Wide a, Wide b) {
    Wide left = parent[a], right = parent[b];
    while (left != right) {
        if (left > right) {
            parent[a] = right;
            if (left == a) return right;
            a = left;
            left = parent[a];
        } else {
            parent[b] = left;
            if (right == b) return left;
            b = right;
            right = parent[b];
        }
    }
    return left;
}

static Components weak(const Graph &g, bool both) {
    const size_t n = g.n();
    Components out{0, std::vector<Wide>(n)};
    auto &ids = out.of;
    if (both) {
        for (size_t v = 0; v < n; ++v) {
            Wide p = v;
            for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i) {
                const Word w = g.to[i];
                if (w >= v) break;
                const Wide other = ids[w];
                if (other != p) p = p == v ? other : join_parents(ids, p, w);
            }
            ids[v] = p;
        }
    } else {
        for (size_t v = 0; v < n; ++v) ids[v] = v;
        for (size_t v = 0; v < n; ++v)
            for (size_t i = g.offsets[v], end = g.offsets[v + 1]; i < end; ++i)
                join_parents(ids, v, g.to[i]);
    }
    for (size_t v = 0; v < n; ++v) ids[v] = ids[v] == v ? out.count++ : ids[ids[v]];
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
