// Turns sparse fixtures into shuffled edge lists, and generates many tiny multigraphs.
#include <algorithm>
#include <cstdint>
#include <fstream>
#include <functional>
#include <queue>
#include <random>
#include <string>
#include <vector>

using Word = uint32_t;
struct Edge { Word from, to, weight; };
using Edges = std::vector<Edge>;
using Arcs = std::vector<std::vector<std::pair<Word, Word>>>;

static Word draw(std::mt19937 &rng, Word n) { return rng() % n; }

static void shuffle(Edges &edges, std::mt19937 &rng) {
    for (size_t i = edges.size(); i > 1; --i) std::swap(edges[i - 1], edges[rng() % i]);
}

// Words: vertices, source, last vertex found by hops, one it cannot reach or that same vertex,
// last vertex settled by cost, edges, then from, to and weight of each edge.
static void append(std::vector<Word> &out, Word n, Word source, const Edges &edges, bool both) {
    Arcs arcs(n);
    for (auto e : edges) {
        arcs[e.from].emplace_back(e.to, e.weight);
        if (both && e.from != e.to) arcs[e.to].emplace_back(e.from, e.weight);
    }
    for (auto &row : arcs) std::sort(row.begin(), row.end());
    std::vector<bool> seen(n);
    std::vector<Word> queue{source};
    seen[source] = true;
    for (size_t head = 0; head < queue.size(); ++head)
        for (auto [w, cost] : arcs[queue[head]])
            if (!seen[w]) {
                seen[w] = true;
                queue.push_back(w);
            }
    Word miss = queue.back();
    for (Word v = 0; v < n; ++v)
        if (!seen[v]) miss = v;
    using Item = std::pair<uint64_t, Word>;
    std::vector<uint64_t> distance(n, UINT64_MAX);
    std::priority_queue<Item, std::vector<Item>, std::greater<Item>> open;
    Item last{0, source};
    open.push(last);
    distance[source] = 0;
    while (!open.empty()) {
        auto [cost, v] = open.top();
        open.pop();
        if (cost != distance[v]) continue;
        last = {cost, v};
        for (auto [w, weight] : arcs[v])
            if (cost + weight < distance[w]) {
                distance[w] = cost + weight;
                open.push({distance[w], w});
            }
    }
    for (Word x : {n, source, queue.back(), miss, last.second, Word(edges.size())}) out.push_back(x);
    for (auto e : edges)
        for (Word x : {e.from, e.to, e.weight}) out.push_back(x);
}

static void save(const std::string &name, const std::vector<Word> &words) {
    std::ofstream out;
    out.exceptions(std::ios::failbit | std::ios::badbit);
    out.open(name, std::ios::binary);
    out.write(reinterpret_cast<const char *>(words.data()), words.size() * sizeof(Word));
    out.close();
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const std::string input(argv[1]), output(argv[2]);
    std::mt19937 rng(27491095);
    std::vector<Word> undirected, directed, dag;
    if (input == "tiny") {
        const Word graphs = 4096;
        undirected = directed = dag = {graphs};
        for (Word g = 0; g < graphs; ++g) {
            const Word n = 1 + draw(rng, 16), m = draw(rng, 3 * n);
            Edges edges, forward;
            for (Word i = 0; i < m; ++i) {
                Edge e{draw(rng, n), draw(rng, n), draw(rng, 4)};
                edges.push_back(e);
                if (e.from != e.to) forward.push_back({std::max(e.from, e.to), std::min(e.from, e.to), e.weight});
            }
            const Word source = draw(rng, n);
            append(undirected, n, source, edges, true);
            append(directed, n, source, edges, false);
            append(dag, n, source, forward, false);
        }
    } else {
        std::ifstream in;
        in.exceptions(std::ios::failbit | std::ios::badbit);
        in.open(input, std::ios::binary);
        Word head[2];
        in.read(reinterpret_cast<char *>(head), sizeof head);
        const Word n = head[0], source = head[1];
        std::vector<Word> row(n + 1), rank(n);
        in.read(reinterpret_cast<char *>(row.data()), 4 * row.size());
        std::vector<Word> column(row[n]);
        in.read(reinterpret_cast<char *>(column.data()), 4 * column.size());
        for (Word v = 0; v < n; ++v) rank[v] = v;
        for (size_t i = n; i > 1; --i) std::swap(rank[i - 1], rank[rng() % i]);
        Edges pairs, half, forward;
        for (Word u = 0; u < n; ++u)
            for (Word k = row[u]; k < row[u + 1]; ++k) {
                const Edge e{u, column[k], 1 + draw(rng, 255)};
                if (e.from < e.to) pairs.push_back(e);
                if (rng() % 2) half.push_back(e);
                if (rank[e.from] < rank[e.to]) forward.push_back(e);
            }
        undirected = directed = dag = {1};
        for (Edges *edges : {&pairs, &half, &forward}) shuffle(*edges, rng);
        append(undirected, n, source, pairs, true);
        append(directed, n, source, half, false);
        append(dag, n, source, forward, false);
    }
    save(output + ".undirected", undirected);
    save(output + ".directed", directed);
    save(output + ".dag", dag);
}
