// Writes the graphs, queries and expected costs that both sides read.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <functional>
#include <queue>
#include <random>
#include <string>
#include <tuple>
#include <vector>

using Word = uint32_t;
using Wide = uint64_t;
struct Edge { Word from, to, weight; };
struct Query { Word source, target; Wide cost; };

static std::mt19937 generator(27491095);
static Word below(Word n) { return Wide(generator()) * n >> 32; }

// The textbook algorithm, for the expected costs only.
static std::vector<Wide> dijkstra(const std::vector<std::vector<std::pair<Word, Word>>> &rows, Word source) {
    std::vector<Wide> cost(rows.size(), ~Wide(0));
    std::priority_queue<std::pair<Wide, Word>, std::vector<std::pair<Wide, Word>>, std::greater<>> open;
    open.push({cost[source] = 0, source});
    while (!open.empty()) {
        const auto [d, v] = open.top();
        open.pop();
        if (d != cost[v]) continue;
        for (const auto &[w, weight] : rows[v])
            if (d + weight < cost[w]) open.push({cost[w] = d + weight, w});
    }
    return cost;
}

static Word root(Wide x) {
    Wide r = std::sqrt(double(x));
    while (r * r > x) --r;
    while ((r + 1) * (r + 1) <= x) ++r;
    return r;
}

int main(int argc, char **argv) {
    if (argc != 5) return 2;
    const std::string kind = argv[1];
    const Word side = std::atoi(argv[2]), count = std::atoi(argv[3]);
    Word n = side, width = 0;
    bool both = false;
    std::vector<Edge> edges;
    std::vector<Word> x, y;
    if (kind == "chain") {
        // Every vertex leads to the next three. Single steps are cheapest.
        width = n;
        for (Word step = 1; step <= 3; ++step)
            for (Word v = 0; v + step < n; ++v) edges.push_back({v, v + step, 2 * step - 1});
    } else if (kind == "grid") {
        // A map of 8 by 8 patches of terrain with walls. An arc costs what its target's terrain does.
        n = side * side;
        width = side;
        std::vector<Word> cell(n), patch((side / 8 + 1) * (side / 8 + 1));
        const Word terrain[] = {1, 1, 1, 2, 2, 3, 5};
        for (Word &p : patch) p = terrain[below(7)];
        for (Word v = 0; v < n; ++v) cell[v] = below(10) ? patch[v / side / 8 * (side / 8 + 1) + v % side / 8] : 0;
        for (Word wall = n / 128; wall--;) {
            const Word length = 4 + below(13), step = below(2) ? 1 : side;
            Word v = below(n);
            for (Word i = 0; i < length && v < n; ++i, v += step) {
                cell[v] = 0;
                if (step == 1 && v % side == side - 1) break;
            }
        }
        for (Word v = 0; v < n; ++v) {
            auto join = [&](Word a, Word b) {
                if (cell[a] && cell[b]) edges.push_back({a, b, cell[b]}), edges.push_back({b, a, cell[a]});
            };
            if (v % side != side - 1) join(v, v + 1);
            if (v + side < n) join(v, v + side);
        }
    } else if (kind == "road") {
        // Crossings near the points of a lattice. Every 4th line is a main road and every 16th a
        // highway, on which a unit of length takes 2, 3 and 6 times less than the slowest one.
        n = side * side;
        both = true;
        for (Word v = 0; v < n; ++v) {
            x.push_back(v % side * 100 + below(71));
            y.push_back(v / side * 100 + below(71));
        }
        auto join = [&](Word a, Word b, Word line) {
            const Word speed = line % 16 == 8 ? 6 : line % 4 == 0 ? 3 : 2;
            if (speed == 2 && below(100) < 38) return;
            const Wide dx = Wide(x[a]) - x[b], dy = Wide(y[a]) - y[b];
            // In twelfths of the time of the fastest unit, rounded up.
            const Word length = root(144 * (dx * dx + dy * dy)) + 1;
            edges.push_back({a, b, (length * (6 / speed) + 11) / 12 + below(4)});
        };
        for (Word v = 0; v < n; ++v) {
            if (v % side != side - 1) join(v, v + 1, v / side);
            if (v + side < n) join(v, v + side, v % side);
        }
    } else return 2;
    std::shuffle(edges.begin(), edges.end(), generator);
    std::vector<std::vector<std::pair<Word, Word>>> rows(n);
    for (const Edge &e : edges) {
        rows[e.from].push_back({e.to, e.weight});
        if (both) rows[e.to].push_back({e.from, e.weight});
    }
    std::vector<Query> queries;
    while (queries.size() < count) {
        Word source = below(n), target = below(n);
        if (kind == "chain") source = below(n / 8), target = n - 1 - below(n / 8);
        if (rows[source].empty() || rows[target].empty()) continue;
        const Wide cost = dijkstra(rows, source)[target];
        if (cost != ~Wide(0) && source != target) queries.push_back({source, target, cost});
    }
    std::ofstream out(argv[4], std::ios::binary);
    auto word = [&](Word w) { out.write(reinterpret_cast<const char *>(&w), 4); };
    for (Word w : {n, Word(both), width, Word(edges.size()), count}) word(w);
    for (const Edge &e : edges) word(e.from), word(e.to), word(e.weight);
    for (const Query &q : queries) word(q.source), word(q.target), word(q.cost), word(q.cost >> 32);
    // Straight-line distance at the highest speed, for each query and vertex.
    if (!width)
        for (const Query &q : queries)
            for (Word v = 0; v < n; ++v) {
                const Wide dx = Wide(x[v]) - x[q.target], dy = Wide(y[v]) - y[q.target];
                word(root(dx * dx + dy * dy));
            }
    return out.flush() ? 0 : 1;
}
