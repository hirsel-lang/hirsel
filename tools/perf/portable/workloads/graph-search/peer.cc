// The native side: A* and bidirectional Dijkstra over compressed rows with space that is made once.
//
// Both queues hold one level at a time, the least open key. Later vertices wait in linked lists by
// the highest base-64 digit in which their key differs from the level's, so a vertex moves at most
// 11 times and can leave its list at once when its cost falls.
#include <fcntl.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <functional>
#include <iterator>
#include <stdexcept>
#include <string>
#include <tuple>
#include <vector>

using Word = uint32_t;
using Wide = uint64_t;
constexpr Word END = ~Word(0);
constexpr Wide MAX = ~Wide(0);

struct Arc { Word from, to; Wide weight; };
struct Graph {
    std::vector<Word> offsets, to;
    std::vector<Wide> weight;
};
struct Query { Word source, target; Wide cost; };
struct Input {
    Word n = 0, width = 0;
    bool both = false;
    Graph ahead, behind;
    std::vector<Query> queries;
    std::vector<Wide> rest;
};

static Graph build(Word n, std::vector<Arc> arcs) {
    std::sort(arcs.begin(), arcs.end(), [](const Arc &a, const Arc &b) {
        return std::tie(a.from, a.to, a.weight) < std::tie(b.from, b.to, b.weight);
    });
    Graph g;
    g.offsets.assign(size_t(n) + 1, 0);
    for (const Arc &a : arcs) {
        ++g.offsets[a.from + 1];
        g.to.push_back(a.to);
        g.weight.push_back(a.weight);
    }
    for (Word v = 0; v < n; ++v) g.offsets[v + 1] += g.offsets[v];
    return g;
}

static Input read(const char *path) {
    std::ifstream file(path, std::ios::binary);
    const std::vector<char> raw{std::istreambuf_iterator<char>(file), {}};
    size_t at = 0;
    auto word = [&] {
        Word x;
        if (raw.size() - at < 4) throw std::runtime_error("short input");
        std::memcpy(&x, raw.data() + at, 4);
        at += 4;
        return x;
    };
    Input in;
    in.n = word();
    in.both = word();
    in.width = word();
    const Word edges = word(), queries = word();
    std::vector<Arc> arcs, turned;
    for (Word i = 0; i < edges; ++i) {
        const Word from = word(), to = word(), weight = word();
        arcs.push_back({from, to, weight});
        (in.both ? arcs : turned).push_back({to, from, weight});
    }
    in.ahead = build(in.n, std::move(arcs));
    if (!in.both) in.behind = build(in.n, std::move(turned));
    for (Word i = 0; i < queries; ++i) {
        const Word source = word(), target = word();
        const Wide low = word();
        in.queries.push_back({source, target, low | Wide(word()) << 32});
    }
    if (!in.width)
        for (size_t i = size_t(queries) * in.n; i--;) in.rest.push_back(word());
    if (at != raw.size()) throw std::runtime_error("trailing input");
    return in;
}

// The key of a vertex is its cost and rest together.
struct alignas(32) Node { Wide cost, rest; Word previous, round, next, back; };

struct Lists {
    Wide level = 0, filled[11] = {};
    unsigned shift = 0;
    Word heads[704];

    Lists() { std::fill(heads, heads + 704, END); }

    void clear() {
        for (int d = 0; d < 11; ++d)
            for (; filled[d]; filled[d] &= filled[d] - 1) heads[64 * d + __builtin_ctzll(filled[d])] = END;
    }

    void link(Node *nodes, Word v, Wide key) {
        const Wide x = key ^ level;
        const unsigned d = x < 64 ? 0 : (63 - __builtin_clzll(x)) / 6;
        const unsigned digit = key >> 6 * d & 63, slot = 64 * d + digit;
        const Word head = heads[slot];
        nodes[v].next = head;
        nodes[v].back = END - 1 - slot;
        if (head != END) nodes[head].back = v;
        heads[slot] = v;
        filled[d] |= Wide(1) << digit;
    }

    void unlink(Node *nodes, Word v) {
        const Word next = nodes[v].next, back = nodes[v].back;
        if (next != END) nodes[next].back = back;
        if (back < END - 1024) {
            nodes[back].next = next;
            return;
        }
        const unsigned slot = END - 1 - back;
        heads[slot] = next;
        if (next == END) filled[slot / 64] &= ~(Wide(1) << slot % 64);
    }

    // Move the level to the least key and take the list of its vertices. Later ones of the same key
    // start a new list. END if no vertex waits.
    Word take(Node *nodes) {
        if (filled[0]) {
            const unsigned digit = __builtin_ctzll(filled[0]);
            filled[0] &= filled[0] - 1;
            level = (level & ~Wide(63)) | digit;
            const Word v = heads[digit];
            heads[digit] = END;
            return v;
        }
        for (int d = 1; d < 11; ++d) {
            if (!filled[d]) continue;
            const unsigned slot = 64 * d + __builtin_ctzll(filled[d]);
            filled[d] &= filled[d] - 1;
            Word v = heads[slot], first = END;
            heads[slot] = END;
            Wide least = MAX;
            for (Word u = v; u != END; u = nodes[u].next) least = std::min(least, nodes[u].cost + nodes[u].rest);
            level = least >> shift;
            while (v != END) {
                const Word next = nodes[v].next;
                const Wide key = (nodes[v].cost + nodes[v].rest) >> shift;
                if (key == level) {
                    nodes[v].next = first;
                    first = v;
                } else {
                    link(nodes, v, key);
                }
                v = next;
            }
            return first;
        }
        return END;
    }
};

// A four-way heap of whole numbers.
struct Near {
    std::vector<Wide> store;
    Wide *slots;
    size_t size = 0;

    explicit Near(size_t n) : store(n + 8) {
        slots = store.data();
        while (reinterpret_cast<uintptr_t>(slots + 1) & 31) ++slots;
    }

    void push(Wide x) { rise(size++, x); }

    void rise(size_t at, Wide x) {
        while (at) {
            const size_t above = (at - 1) / 4;
            if (slots[above] < x) break;
            slots[at] = slots[above];
            at = above;
        }
        slots[at] = x;
    }

    Wide pop() { return replace(slots[--size]); }

    // Put x in the place of the least.
    Wide replace(Wide x) {
        const Wide first = slots[0];
        size_t at = 0;
        for (size_t c = 1; c < size; c = 4 * at + 1) {
            size_t child = c;
            Wide least = slots[c];
            if (c + 4 <= size) {
                const Wide a = slots[c], b = slots[c + 1], d = slots[c + 2], e = slots[c + 3];
                const Wide x = std::min(a, b), y = std::min(d, e);
                const size_t i = c + (b < a), j = c + 2 + (e < d);
                child = y < x ? j : i;
                least = std::min(x, y);
            } else {
                for (size_t i = c + 1; i < size; ++i) {
                    child = slots[i] < least ? i : child;
                    least = std::min(least, slots[i]);
                }
            }
            slots[at] = least;
            at = child;
        }
        rise(at, x);
        return first;
    }
};

struct Table {
    const Wide *rest;
    Wide operator()(Word v) const { return rest[v]; }
};

struct Manhattan {
    Wide width, row, column, inverse;
    Manhattan(Wide w, Word target) : width(w), row(target / w), column(target % w), inverse(MAX / w + 1) {}
    Wide operator()(Word v) const {
        const Wide r = static_cast<unsigned __int128>(inverse) * v >> 64, c = v - r * width;
        return (r > row ? r - row : row - r) + (c > column ? c - column : column - c);
    }
};

// Settles the least sum of cost and estimate, then the least estimate, then the lowest vertex. The
// estimates must be consistent and below 2^32.
struct Astar {
    std::vector<Node> nodes;
    std::vector<Wide> path;
    size_t length = 0;
    Word round = 0;
    Lists later;
    Near near;

    explicit Astar(const Input &in) : nodes(in.n), path(in.n), near(in.n) {}

    Wide run(const Input &in, size_t i) {
        const Query &q = in.queries[i];
        return in.width ? search(in.ahead, q.source, q.target, Manhattan(in.width, q.target))
                        : search(in.ahead, q.source, q.target, Table{in.rest.data() + i * in.n});
    }

    template <class E> Wide search(const Graph &g, Word source, Word target, E estimate) {
        const Word now = ++round, *offsets = g.offsets.data(), *to = g.to.data();
        const Wide *weight = g.weight.data();
        Node *node = nodes.data();
        later.clear();
        near.size = 0;
        const Wide start = estimate(source);
        node[source] = {0, start, source, now, END, END};
        // The first of the vertices that the last one put at the level. It seldom has to enter the heap.
        Wide fresh = MAX, level = later.level = 0;
        later.link(node, source, start);
        for (;;) {
            Word v;
            if (fresh != MAX) {
                v = near.size && near.slots[0] < fresh ? near.replace(fresh) : fresh;
                fresh = MAX;
                if (node[v].cost + node[v].rest != level) continue;
            } else if (near.size) {
                v = near.pop();
                if (node[v].cost + node[v].rest != level) continue;
            } else {
                v = later.take(node);
                if (v == END) return MAX;
                level = later.level;
                if (node[v].next != END) {
                    for (; v != END; v = node[v].next) near.push(node[v].rest << 32 | v);
                    continue;
                }
            }
            const Wide cost = node[v].cost;
            if (v == target) return trace(source, target);
            for (Word i = offsets[v], end = offsets[v + 1]; i < end; ++i) {
                const Wide next = cost + weight[i];
                const Word w = to[i];
                Node &x = node[w];
                if (x.round != now) {
                    x.rest = estimate(w);
                    x.round = now;
                } else {
                    if (x.cost <= next) continue;
                    if (x.cost + x.rest > level) later.unlink(node, w);
                }
                x.cost = next;
                x.previous = v;
                const Wide key = next + x.rest;
                if (key == level) {
                    const Wide y = x.rest << 32 | w;
                    if (fresh != MAX) near.push(std::max(fresh, y));
                    fresh = std::min(fresh, y);
                }
                else if (key > level) later.link(node, w, key);
                else throw std::runtime_error("inconsistent estimate");
            }
        }
    }

    Wide trace(Word source, Word target) {
        length = 1;
        for (Word v = target; v != source; v = nodes[v].previous) ++length;
        Word v = target;
        for (size_t i = length; i--; v = nodes[v].previous) path[i] = v;
        return nodes[target].cost;
    }

    const Wide *route() const { return path.data(); }
};

// Searches from both ends and returns the path that Dijkstra's algorithm takes when it settles
// equal costs by vertex. Side s of vertex v is node 2v + s.
struct Bidirectional {
    const Graph *graphs[2];
    std::vector<Node> nodes;
    std::vector<Wide> path;
    std::vector<Word> stack, heap;
    Lists open[2];
    size_t length = 0, size = 0;
    Wide best = 0, least = MAX;
    Word round = 0;

    explicit Bidirectional(const Input &in)
        : graphs{&in.ahead, in.both ? &in.ahead : &in.behind}, nodes(2 * size_t(in.n)), path(in.n), stack(in.n) {
        for (const Wide w : in.ahead.weight) least = std::min(least, w);
        // Vertices whose costs differ by less than the least weight cannot improve each other.
        open[0].shift = open[1].shift = least ? 63 - __builtin_clzll(least) : 0;
    }

    Wide run(const Input &in, size_t i) {
        const Query &q = in.queries[i];
        const Word now = ++round;
        const unsigned shift = open[0].shift;
        Node *node = nodes.data();
        size_t count[2] = {1, 1};
        Word first[2];
        best = MAX;
        size = 0;
        for (Word s = 0; s < 2; ++s) {
            const Word root = 2 * (s ? q.target : q.source) + s;
            open[s].clear();
            open[s].level = 0;
            node[root] = {0, 0, END, now, END, END};
            first[s] = root;
        }
        // An open vertex on each side and an arc between them are on every path not yet found.
        while ((open[0].level << shift) + (open[1].level << shift) + least <= best) {
            const Word s = count[0] > count[1];
            const Word *offsets = graphs[s]->offsets.data(), *to = graphs[s]->to.data();
            const Wide *weight = graphs[s]->weight.data();
            Lists &lists = open[s];
            size_t waiting = count[s];
            for (Word at = first[s]; at != END;) {
                const Word v = at / 2;
                const Wide cost = node[at].cost;
                at = node[at].next;
                --waiting;
                for (Word i = offsets[v], end = offsets[v + 1]; i < end; ++i) {
                    const Wide next = cost + weight[i];
                    const Word w = 2 * to[i] + s;
                    Node &x = node[w];
                    const bool seen = x.round == now;
                    if (next > best || (seen && x.cost <= next)) continue;
                    if (seen) lists.unlink(node, w);
                    else ++waiting;
                    x.cost = next;
                    x.previous = END;
                    x.round = now;
                    lists.link(node, w, next >> shift);
                    const Node &other = node[w ^ 1];
                    if (other.round != now || next + other.cost > best) continue;
                    if (next + other.cost < best) size = 0;
                    best = next + other.cost;
                    stack[size++] = w / 2;
                }
            }
            count[s] = waiting;
            first[s] = lists.take(node);
            if (first[s] == END) break;
        }
        if (best == MAX) return MAX;
        carry();
        size_t start = path.size();
        for (Word v = q.target; v != q.source; v = before(q.source, v)) path[--start] = v;
        path[--start] = q.source;
        length = path.size() - start;
        return best;
    }

    // Give the vertices of all cheapest paths past the meeting points their cost from the source.
    void carry() {
        const Graph &g = *graphs[0];
        while (size) {
            const Word v = stack[--size];
            const Wide rest = nodes[2 * v + 1].cost;
            for (Word i = g.offsets[v]; i < g.offsets[v + 1]; ++i) {
                const Word w = g.to[i];
                const Node &far = nodes[2 * w + 1];
                if (far.round != round || far.cost + g.weight[i] != rest) continue;
                Node &x = nodes[2 * w];
                if (x.round == round && x.cost == best - far.cost) continue;
                x = {best - far.cost, 0, END, round, END, END};
                stack[size++] = w;
            }
        }
    }

    bool leads(Word u, Wide weight, Wide cost) const {
        const Node &x = nodes[2 * u];
        return x.round == round && x.cost + weight == cost;
    }

    Word before(Word source, Word v) {
        const Graph &g = *graphs[1];
        const Wide cost = nodes[2 * v].cost;
        Word from = END;
        Wide low = MAX;
        bool single = true;
        for (Word i = g.offsets[v]; i < g.offsets[v + 1]; ++i) {
            const Word u = g.to[i];
            const Wide c = nodes[2 * u].cost;
            if (!leads(u, g.weight[i], cost) || c > low) continue;
            single = c < low || (single && u == from);
            from = u;
            low = c;
        }
        if (single) return from;
        if (nodes[2 * from].previous == END) rank(source, v, low);
        for (Word i = g.offsets[v]; i < g.offsets[v + 1]; ++i) {
            const Word u = g.to[i];
            if (leads(u, g.weight[i], cost) && nodes[2 * u].cost == low &&
                nodes[2 * u].previous < nodes[2 * from].previous)
                from = u;
        }
        return from;
    }

    // Number the vertices of one cost before v in the order in which Dijkstra's algorithm settles
    // them. One is open from the start if an arc of positive weight leads to it.
    void rank(Word source, Word v, Wide level) {
        constexpr Word closed = END - 1;
        const Graph &g = *graphs[0], &r = *graphs[1];
        const Wide cost = nodes[2 * v].cost;
        const auto order = std::greater<Word>();
        auto close = [&](Word u) {
            if (nodes[2 * u].previous == END) nodes[2 * u].previous = closed, stack[size++] = u;
        };
        auto push = [&](Word u) {
            nodes[2 * u].previous = closed - 1;
            heap.push_back(u);
            std::push_heap(heap.begin(), heap.end(), order);
        };
        heap.clear();
        for (Word i = r.offsets[v]; i < r.offsets[v + 1]; ++i)
            if (leads(r.to[i], r.weight[i], cost) && nodes[2 * r.to[i]].cost == level) close(r.to[i]);
        while (size) {
            const Word w = stack[--size];
            bool ready = w == source;
            for (Word i = r.offsets[w]; i < r.offsets[w + 1]; ++i) {
                if (!leads(r.to[i], r.weight[i], level)) continue;
                if (r.weight[i]) ready = true;
                else close(r.to[i]);
            }
            if (ready) push(w);
        }
        for (Word count = 0; !heap.empty(); ++count) {
            const Word u = heap.front();
            std::pop_heap(heap.begin(), heap.end(), order);
            heap.pop_back();
            nodes[2 * u].previous = count;
            for (Word i = g.offsets[u]; i < g.offsets[u + 1]; ++i) {
                const Node &x = nodes[2 * g.to[i]];
                if (!g.weight[i] && x.round == round && x.cost == level && x.previous == closed) push(g.to[i]);
            }
        }
    }

    const Wide *route() const { return path.data() + path.size() - length; }
};

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    const int control = open(fifo[0], O_WRONLY);
    if (control < 0 || write(control, command, std::strlen(command)) != ssize_t(std::strlen(command)))
        throw std::runtime_error("perf control");
    close(control);
    const int answer = open(fifo[1], O_RDONLY);
    char got[5];
    for (ssize_t have = 0; have < 5;) {
        const ssize_t k = ::read(answer, got + have, 5 - have);
        if (k <= 0) throw std::runtime_error("perf answer");
        have += k;
    }
    close(answer);
    if (std::memcmp(got, "ack\n", 5)) throw std::runtime_error("perf answer");
}

static Wide mix(Wide digest, Wide x) { return (digest ^ x) * 1099511628211u; }

// Every step is an arc and the cheapest arcs add up to the cost.
static void check(const Graph &g, const Query &q, const Wide *route, size_t length) {
    if (!length || route[0] != q.source || route[length - 1] != q.target) throw std::runtime_error("wrong ends");
    Wide sum = 0;
    for (size_t k = 1; k < length; ++k) {
        Wide weight = MAX;
        for (Word i = g.offsets[route[k - 1]]; i < g.offsets[route[k - 1] + 1]; ++i)
            if (g.to[i] == route[k]) weight = std::min(weight, g.weight[i]);
        if (weight == MAX) throw std::runtime_error("no such arc");
        sum += weight;
    }
    if (sum != q.cost) throw std::runtime_error("wrong route");
}

template <class Search> static int bench(const Input &in, Wide rounds, char **fifo) {
    Search search(in);
    Wide digest = 14695981039346656037u, expected = digest;
    for (size_t i = 0; i < in.queries.size(); ++i) {
        const Wide cost = search.run(in, i);
        if (cost != in.queries[i].cost) throw std::runtime_error("wrong cost");
        check(in.ahead, in.queries[i], search.route(), search.length);
        digest = mix(mix(digest, cost), search.length);
        for (size_t k = 0; k < search.length; ++k) digest = mix(digest, search.route()[k]);
        expected = mix(mix(mix(expected, cost), search.length), search.route()[search.length / 2]);
    }
    bool same = true;
    toggle(fifo, "enable\n");
    const auto start = std::chrono::steady_clock::now();
    for (Wide r = 0; r < rounds; ++r) {
        Wide found = 14695981039346656037u;
        for (size_t i = 0; i < in.queries.size(); ++i) {
            const Wide cost = search.run(in, i);
            found = mix(mix(mix(found, cost), search.length), search.route()[search.length / 2]);
        }
        same &= found == expected;
    }
    const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start);
    toggle(fifo, "disable\n");
    if (!same) throw std::runtime_error("a round differs");
    std::printf("{\"rounds\":%lu,\"units\":%lu,\"digest\":\"%016lx\",\"kernel_ns\":%ld}\n", rounds,
                rounds * in.queries.size(), digest, ns.count());
    return 0;
}

int main(int argc, char **argv) try {
    if (argc != 4 && !(argc == 7 && !std::strcmp(argv[4], "--perf-fifo"))) return 2;
    const std::string mode = argv[1];
    const Input in = read(argv[2]);
    const Wide rounds = std::strtoull(argv[3], nullptr, 10);
    char **fifo = argc == 7 && !access(argv[5], F_OK) && !access(argv[6], F_OK) ? argv + 5 : nullptr;
    if (!rounds) return 2;
    if (mode == "astar") return bench<Astar>(in, rounds, fifo);
    if (mode == "bidirectional") return bench<Bidirectional>(in, rounds, fifo);
    return 2;
} catch (const std::exception &error) {
    std::fprintf(stderr, "%s\n", error.what());
    return 1;
}
