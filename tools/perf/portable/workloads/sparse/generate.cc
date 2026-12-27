// Adapted from GAP's generator.h. See third_party/gapbs/LICENSE.
#include <algorithm>
#include <cstdint>
#include <fstream>
#include <numeric>
#include <random>
#include <string>
#include <vector>

using Word = uint32_t;
using Edge = std::pair<Word, Word>;
using Edges = std::vector<Edge>;

static Edges graph(unsigned scale, unsigned factor, bool kron, Word seed) {
    const Word n = 1u << scale;
    std::vector<Word> ids(n);
    std::iota(ids.begin(), ids.end(), 0);
    std::mt19937 rng(seed);
    if (kron) {
        for (Word i = n; i > 1; --i) {
            const uint64_t limit = (uint64_t(1) << 32) / i * i;
            Word r;
            do r = rng(); while (r >= limit);
            std::swap(ids[i - 1], ids[r % i]);
        }
    }
    Edges edges;
    edges.reserve(2 * factor * n);
    const Word a = 0.57 * UINT32_MAX, b = 0.19 * UINT32_MAX;
    for (Word k = 0; k < n * factor; ++k) {
        if (k % (1 << 18) == 0) rng.seed(seed + (k >> 18));
        Word u = 0, v = 0;
        if (kron) {
            for (unsigned bit = 0; bit < scale; ++bit) {
                Word r = rng();
                u = 2 * u + (r >= a + b);
                v = 2 * v + (r < a + b ? r > a : r > a + b + b);
            }
            u = ids[u];
            v = ids[v];
        } else {
            u = rng() & (n - 1);
            v = rng() & (n - 1);
        }
        if (u != v) {
            edges.emplace_back(u, v);
            edges.emplace_back(v, u);
        }
    }
    std::sort(edges.begin(), edges.end());
    edges.erase(std::unique(edges.begin(), edges.end()), edges.end());
    return edges;
}

static void save(const std::string &name, Word n, const Edges &edges, Word root) {
    std::vector<Word> words{n, root};
    words.resize(n + 3);
    words.reserve(words.size() + edges.size());
    for (auto e : edges) {
        ++words[3 + e.first];
        words.push_back(e.second);
    }
    std::partial_sum(words.begin() + 2, words.begin() + n + 3, words.begin() + 2);
    std::ofstream out;
    out.exceptions(std::ios::failbit | std::ios::badbit);
    out.open(name, std::ios::binary);
    out.write(reinterpret_cast<const char *>(words.data()), words.size() * sizeof(Word));
    out.close();
}

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    const unsigned scale = std::stoul(argv[1]);
    const bool kron = std::string(argv[2]) == "kron";
    if (scale < 5 || scale > 21 || (!kron && std::string(argv[2]) != "uniform")) return 2;
    const Word n = 1u << scale, seed = 27491095;
    const std::string path(argv[3]);
    save(path + ".b", n, graph(scale, 1, kron, seed + 10000), 0);
    auto edges = graph(scale, 3, kron, seed);
    std::vector<Word> degree(n), order(n), rank(n);
    for (auto e : edges) ++degree[e.first];
    Word root = 0;
    while (root < n && degree[root] != 6) ++root;
    if (root == n) root = std::max_element(degree.begin(), degree.end()) - degree.begin();
    save(path, n, edges, root);
    std::iota(order.begin(), order.end(), 0);
    std::stable_sort(order.begin(), order.end(), [&](Word a, Word b) { return degree[a] > degree[b]; });
    for (Word i = 0; i < n; ++i) rank[order[i]] = i;
    for (auto &e : edges) e = Edge(rank[e.first], rank[e.second]);
    std::sort(edges.begin(), edges.end());
    save(path + ".tri", n, edges, rank[root]);
}
