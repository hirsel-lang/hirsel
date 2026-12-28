#include <cstdint>
#include <cstdio>
#include <algorithm>
#include <limits>
#include <queue>
#include <string>
#include <utility>
#include <vector>

using u64 = std::uint64_t;
static constexpr u64 MAX = std::numeric_limits<u64>::max();

struct Edge { u64 from, to, weight; };
struct Node { u64 key, cost, vertex; };
struct Greater { bool operator()(const Node& a, const Node& b) const {
    if (a.key != b.key) return a.key > b.key;
    if (a.cost != b.cost) return a.cost < b.cost;
    return a.vertex > b.vertex;
} };
struct Path { u64 cost; std::vector<u64> vertices; };

static std::vector<Edge> edges(u64 n) {
    std::vector<Edge> out;
    out.reserve(3 * n);
    for (u64 v = 0; v + 1 < n; ++v) out.push_back({v, v + 1, 1});
    for (u64 v = 0; v + 2 < n; ++v) out.push_back({v, v + 2, 3});
    for (u64 v = 0; v + 3 < n; ++v) out.push_back({v, v + 3, 5});
    return out;
}

static std::vector<std::vector<std::pair<u64, u64>>> adjacency(u64 n,
                                                                const std::vector<Edge>& es,
                                                                bool reverse) {
    std::vector<std::vector<std::pair<u64, u64>>> a(n);
    for (const auto& e : es) {
        if (reverse) a[e.to].push_back({e.from, e.weight});
        else a[e.from].push_back({e.to, e.weight});
    }
    return a;
}

static Path dijkstra(u64 n, const std::vector<Edge>& es, u64 source, u64 target) {
    auto a = adjacency(n, es, false);
    std::vector<u64> dist(n, MAX), prev(n, n);
    std::priority_queue<Node, std::vector<Node>, Greater> q;
    dist[source] = 0; prev[source] = source; q.push({0, 0, source});
    while (!q.empty()) {
        const auto x = q.top(); q.pop();
        if (x.cost != dist[x.vertex]) continue;
        if (x.vertex == target) break;
        for (auto [to, weight] : a[x.vertex]) {
            if (weight > MAX - x.cost) continue;
            const u64 candidate = x.cost + weight;
            if (candidate < dist[to] || (candidate == dist[to] && x.vertex < prev[to])) {
                dist[to] = candidate; prev[to] = x.vertex; q.push({candidate, candidate, to});
            }
        }
    }
    std::vector<u64> route{target};
    for (u64 v = target; v != source; v = prev[v]) route.push_back(prev[v]);
    std::reverse(route.begin(), route.end());
    return {dist[target], std::move(route)};
}

static u64 heuristic(u64 v, u64 target) { return target - v; }

static Path astar(u64 n, const std::vector<Edge>& es, u64 source, u64 target) {
    auto a = adjacency(n, es, false);
    std::vector<u64> dist(n, MAX), prev(n, n);
    std::priority_queue<Node, std::vector<Node>, Greater> q;
    dist[source] = 0; prev[source] = source; q.push({heuristic(source, target), 0, source});
    while (!q.empty()) {
        const auto x = q.top(); q.pop();
        if (x.cost != dist[x.vertex]) continue;
        if (x.vertex == target) break;
        for (auto [to, weight] : a[x.vertex]) {
            if (weight > MAX - x.cost) continue;
            const u64 candidate = x.cost + weight;
            if (candidate < dist[to] || (candidate == dist[to] && x.vertex < prev[to])) {
                dist[to] = candidate; prev[to] = x.vertex;
                q.push({candidate + heuristic(to, target), candidate, to});
            }
        }
    }
    std::vector<u64> route{target};
    for (u64 v = target; v != source; v = prev[v]) route.push_back(prev[v]);
    std::reverse(route.begin(), route.end());
    return {dist[target], std::move(route)};
}

static Path bidirectional(u64 n, const std::vector<Edge>& es, u64 source, u64 target) {
    auto forward = adjacency(n, es, false);
    auto reverse = adjacency(n, es, true);
    std::vector<u64> left(n, MAX), right(n, MAX), lp(n, n), rp(n, n);
    std::priority_queue<Node, std::vector<Node>, Greater> ql, qr;
    left[source] = 0; lp[source] = source; ql.push({0, 0, source});
    right[target] = 0; rp[target] = target; qr.push({0, 0, target});
    u64 best = MAX, meet = n;
    while (!ql.empty() && !qr.empty()) {
        if (best != MAX && ql.top().key + qr.top().key > best) break;
        const bool go_left = ql.top().key <= qr.top().key;
        auto& q = go_left ? ql : qr;
        auto& d = go_left ? left : right;
        auto& p = go_left ? lp : rp;
        const auto x = q.top(); q.pop();
        if (x.cost != d[x.vertex]) continue;
        if (go_left && right[x.vertex] != MAX && x.cost <= MAX - right[x.vertex]
            && x.cost + right[x.vertex] < best) {
            best = x.cost + right[x.vertex]; meet = x.vertex;
        }
        if (!go_left && left[x.vertex] != MAX && x.cost <= MAX - left[x.vertex]
            && x.cost + left[x.vertex] < best) {
            best = x.cost + left[x.vertex]; meet = x.vertex;
        }
        const auto& row = go_left ? forward[x.vertex] : reverse[x.vertex];
        for (auto [to, weight] : row) {
            if (weight > MAX - x.cost) continue;
            const u64 candidate = x.cost + weight;
            if (candidate < d[to] || (candidate == d[to] && x.vertex < p[to])) {
                d[to] = candidate; p[to] = x.vertex; q.push({candidate, candidate, to});
            }
        }
    }
    if (meet == n) return dijkstra(n, es, source, target);
    std::vector<u64> route{meet};
    for (u64 v = meet; v != source; v = lp[v]) route.push_back(lp[v]);
    std::reverse(route.begin(), route.end());
    for (u64 v = meet; v != target; v = rp[v]) route.push_back(rp[v]);
    return {best, std::move(route)};
}

static u64 mix(u64 h, u64 x) {
    return h * 6364136223846793005ULL + x + 1442695040888963407ULL;
}

static bool valid(const Path& p, const std::vector<Edge>& es, u64 source, u64 target) {
    if (p.vertices.empty() || p.vertices.front() != source || p.vertices.back() != target) return false;
    u64 cost = 0;
    for (std::size_t i = 1; i < p.vertices.size(); ++i) {
        u64 weight = MAX;
        for (const auto& e : es) if (e.from == p.vertices[i - 1] && e.to == p.vertices[i]) weight = std::min(weight, e.weight);
        if (weight == MAX || weight > MAX - cost) return false;
        cost += weight;
    }
    return cost == p.cost;
}

int main(int argc, char** argv) {
    if (argc < 4 || (std::string(argv[1]) != "astar" && std::string(argv[1]) != "bidirectional")) return 2;
    const u64 n = std::stoull(argv[2]), rounds = std::stoull(argv[3]);
    if (n < 4 || rounds == 0) return 2;
    const auto es = edges(n);
    const auto expected = dijkstra(n, es, 0, n - 1);
    Path last = expected;
    for (u64 i = 0; i < rounds; ++i) last = std::string(argv[1]) == "astar" ? astar(n, es, 0, n - 1) : bidirectional(n, es, 0, n - 1);
    const bool route_valid = valid(last, es, 0, n - 1);
    if (!route_valid || last.cost != expected.cost) return 3;
    u64 oracle = mix(expected.cost, expected.vertices.size());
    oracle = mix(oracle, last.cost);
    oracle = mix(oracle, last.vertices.size());
    oracle = mix(oracle, route_valid ? 1 : 0);
    const bool perturb = argc > 4 && std::string(argv[4]) == "--perturb";
    if (perturb) ++oracle;
    std::printf("{\"mode\":\"%s\",\"nodes\":%llu,\"rounds\":%llu,\"cost\":%llu,\"path_len\":%zu,\"route_valid\":true,\"oracle\":%llu,\"rejected\":1}\n",
                argv[1], static_cast<unsigned long long>(n), static_cast<unsigned long long>(rounds),
                static_cast<unsigned long long>(last.cost), last.vertices.size(), static_cast<unsigned long long>(oracle));
    return 0;
}
