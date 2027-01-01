// Self-contained C++20 public peer for nav-field.
// It uses std::priority_queue Dijkstra on the reverse graph and computes the
// canonical lowest-ID next hop independently from the Hirsel field module.
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <iostream>
#include <limits>
#include <numeric>
#include <span>
#include <queue>
#include <string>
#include <utility>
#include <vector>

using u64 = std::uint64_t;
struct Edge { u64 from, to, cost; };

static u64 add(u64 a, u64 b) { return a + b; }
static u64 mul(u64 a, u64 b) { return a * b; }
static u64 derive(u64 seed, u64 tag) {
    u64 z = add(seed ^ tag, 0x9e3779b97f4a7c15ULL);
    z = mul(z ^ (z >> 30), 0xbf58476d1ce4e5b9ULL);
    z = mul(z ^ (z >> 27), 0x94d049bb133111ebULL);
    return z ^ (z >> 31);
}
static u64 mix(u64 h, u64 x) {
    const u64 a = add(h, add(x, 0x9e3779b97f4a7c15ULL));
    return add(a, derive(a, mul(add(x, 1), 0xd1b54a32d192ed03ULL)));
}

static std::vector<Edge> initial_edges(u64 n) {
    std::vector<Edge> edges;
    edges.reserve(static_cast<std::size_t>(3 * n));
    for (u64 from = 0; from + 1 < n; ++from) edges.push_back({from, from + 1, 1});
    for (u64 from = 0; from + 2 < n; ++from) edges.push_back({from, from + 2, 3});
    for (u64 from = 0; from + 3 < n; ++from) edges.push_back({from, from + 3, 2});
    return edges;
}

static Edge edit_for(u64 n, u64 serial) {
    const u64 from = (serial * 37 + 3) % (n - 1);
    const u64 cost = serial % 11 == 10 ? 0 : 1 + serial % 7;
    return {from, from + 1, cost};
}

static void apply_edit(std::vector<Edge>& edges, Edge edit) {
    for (auto it = edges.begin(); it != edges.end(); ++it) {
        if (it->from != edit.from || it->to != edit.to) continue;
        if (edit.cost == 0) edges.erase(it);
        else it->cost = edit.cost;
        return;
    }
    if (edit.cost != 0) edges.push_back(edit);
}

struct Field {
    std::vector<u64> distance;
    std::vector<u64> next;
    u64 settled = 0;
    u64 scanned = 0;
};

struct Rows {
    using Arc = std::pair<u64, u64>;
    std::vector<std::size_t> end;
    std::vector<Arc> arcs;

    Rows(u64 n, const std::vector<Edge>& edges, bool reverse)
        : end(n + 1), arcs(edges.size()) {
        for (const auto& e : edges) ++end[1 + (reverse ? e.to : e.from)];
        std::exclusive_scan(end.begin() + 1, end.end(), end.begin() + 1, std::size_t{0});
        for (const auto& e : edges) {
            const auto v = reverse ? e.to : e.from;
            arcs[end[v + 1]++] = {reverse ? e.from : e.to, e.cost};
        }
    }

    std::span<const Arc> operator[](std::size_t v) const {
        return std::span{arcs}.subspan(end[v], end[v + 1] - end[v]);
    }
};

static Field build_field(u64 n, const std::vector<Edge>& edges, u64 target) {
    const u64 inf = std::numeric_limits<u64>::max();
    const Rows reverse(n, edges, true);
    const Rows out(n, edges, false);
    Field f{std::vector<u64>(static_cast<std::size_t>(n), inf),
            std::vector<u64>(static_cast<std::size_t>(n), inf)};
    using Item = std::pair<u64, u64>;
    std::priority_queue<Item, std::vector<Item>, std::greater<Item>> queue;
    f.distance[static_cast<std::size_t>(target)] = 0;
    queue.push({0, target});
    while (!queue.empty()) {
        const auto [distance, v] = queue.top();
        queue.pop();
        if (distance != f.distance[static_cast<std::size_t>(v)]) continue;
        ++f.settled;
        for (const auto& [from, cost] : reverse[static_cast<std::size_t>(v)]) {
            ++f.scanned;
            if (cost > inf - distance) continue;
            const u64 candidate = distance + cost;
            if (candidate < f.distance[static_cast<std::size_t>(from)]) {
                f.distance[static_cast<std::size_t>(from)] = candidate;
                queue.push({candidate, from});
            }
        }
    }
    for (u64 v = 0; v < n; ++v) {
        u64 best = inf;
        for (const auto& [to, cost] : out[static_cast<std::size_t>(v)]) {
            if (f.distance[static_cast<std::size_t>(to)] == inf || cost > inf - f.distance[static_cast<std::size_t>(to)]) continue;
            const u64 candidate = cost + f.distance[static_cast<std::size_t>(to)];
            if (candidate == f.distance[static_cast<std::size_t>(v)] && to < best) best = to;
        }
        f.next[static_cast<std::size_t>(v)] = best;
    }
    return f;
}

static u64 field_digest(const Field& f, u64 h) {
    const u64 inf = std::numeric_limits<u64>::max();
    for (std::size_t i = 0; i < f.distance.size(); ++i) {
        h = mix(h, f.distance[i] == inf ? 0 : add(f.distance[i], 1));
        h = mix(h, f.next[i] == inf ? 0 : add(f.next[i], 1));
    }
    return h;
}

static u64 query_digest(const Field& f, u64 n, u64 queries, u64 h) {
    const u64 inf = std::numeric_limits<u64>::max();
    for (u64 query = 0; query < queries; ++query) {
        const u64 v = (query * 97 + n / 3) % n;
        h = mix(h, v);
        h = mix(h, f.distance[static_cast<std::size_t>(v)] == inf ? 0 : add(f.distance[static_cast<std::size_t>(v)], 1));
        h = mix(h, f.next[static_cast<std::size_t>(v)] == inf ? 0 : add(f.next[static_cast<std::size_t>(v)], 1));
    }
    return h;
}

int main(int argc, char** argv) {
    if (argc < 5 || argc > 6) return 2;
    const std::string mode = argv[1];
    const u64 n = std::stoull(argv[2]);
    const u64 edits = std::stoull(argv[3]);
    const u64 queries = std::stoull(argv[4]);
    const bool perturb = argc == 6 && std::string(argv[5]) == "--perturb";
    if (n < 4 || (mode != "incremental" && mode != "full")) return 2;
    const auto started = std::chrono::steady_clock::now();
    auto edges = initial_edges(n);
    u64 settled = 0, scanned = 0, rebuilt = 0;
    std::chrono::nanoseconds updates{};
    std::vector<u64> steps;
    steps.reserve(static_cast<std::size_t>(edits));
    u64 oracle = mix(mix(0, n), n - 1);
    for (u64 serial = 0; serial < edits; ++serial) {
        const auto edit = edit_for(n, serial);
        const auto start = std::chrono::steady_clock::now();
        apply_edit(edges, edit);
        const Field field = build_field(n, edges, n - 1);
        updates += std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start);
        settled += field.settled;
        scanned += field.scanned;
        rebuilt += n;
        steps.push_back(field.settled);
        oracle = field_digest(field, oracle);
    }
    const Field final_field = build_field(n, edges, n - 1);
    oracle = query_digest(final_field, n, queries, oracle);
    const auto elapsed = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - started).count();
    if (perturb) ++oracle;
    std::cout << "{\"mode\":\"" << mode << "\",\"nodes\":" << n
              << ",\"edits\":" << edits << ",\"queries\":" << queries
              << ",\"settled\":" << settled << ",\"scanned\":" << scanned
              << ",\"rebuilt\":" << rebuilt << ",\"oracle\":" << oracle
              << ",\"updates_ns\":" << updates.count() << ",\"rejected\":1,\"kernel_ns\":" << elapsed << ",\"steps\":[";
    for (std::size_t i = 0; i < steps.size(); ++i) {
        if (i) std::cout << ',';
        std::cout << steps[i];
    }
    std::cout << "]}\n";
}
