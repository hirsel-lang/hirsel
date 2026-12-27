#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <stdexcept>
#include <string>
#include <sys/stat.h>
#include <unistd.h>

#include "kernels.h"

struct Case {
    Word n, source, last, miss, far;
    std::vector<Edge> edges;
};

static void require(bool test) {
    if (!test) throw std::runtime_error("invalid input, result or perf control");
}

static std::vector<Case> read_cases(const std::string &path) {
    std::ifstream in;
    in.exceptions(std::ios::failbit | std::ios::badbit);
    in.open(path, std::ios::binary);
    auto word = [&] {
        Word x;
        in.read(reinterpret_cast<char *>(&x), 4);
        return x;
    };
    std::vector<Case> cases(word());
    for (auto &c : cases) {
        c.n = word(), c.source = word(), c.last = word(), c.miss = word(), c.far = word();
        const Word m = word();
        std::vector<Word> words(3 * size_t(m));
        in.read(reinterpret_cast<char *>(words.data()), 4 * words.size());
        c.edges.reserve(m);
        for (size_t i = 0; i < words.size(); i += 3)
            c.edges.push_back({words[i], words[i + 1], words[i + 2]});
    }
    require(in.peek() == EOF);
    return cases;
}

struct Result {
    Wide digest = 14695981039346656037ull;
    std::ofstream out;
    void word(Wide x) {
        digest = (digest ^ x) * 1099511628211ull;
        if (out.is_open()) out.write(reinterpret_cast<const char *>(&x), 8);
    }
    void words(const std::vector<Wide> &xs) {
        word(xs.size());
        for (Wide x : xs) word(x);
    }
    void add(const Graph &g) {
        word(g.n());
        for (size_t v = 0; v < g.n(); ++v) {
            word(g.offsets[v + 1] - g.offsets[v]);
            for (size_t i = g.offsets[v]; i < g.offsets[v + 1]; ++i) {
                word(g.to[i]);
                word(g.weight[i]);
            }
        }
    }
    void add(const std::optional<Path> &path) {
        word(path ? path->cost : ~Wide(0));
        words(path ? path->vertices : std::vector<Wide>());
    }
    void add(const Components &c) {
        word(c.count);
        words(c.of);
    }
    void add(const std::optional<std::vector<Wide>> &order) { words(order.value()); }
    void add(bool found) { word(found); }
};

struct Window {
    size_t rounds;
    const char *ctl = nullptr, *ack = nullptr;
    void toggle(const char *command) const {
        if (!ctl) return;
        int fd = open(ctl, O_WRONLY);
        require(fd >= 0 && write(fd, command, strlen(command)) == ssize_t(strlen(command)));
        require(close(fd) == 0);
        fd = open(ack, O_RDONLY);
        require(fd >= 0);
        char bytes[5];
        for (size_t pos = 0; pos < sizeof bytes;) {
            ssize_t n = read(fd, bytes + pos, sizeof bytes - pos);
            require(n > 0);
            pos += n;
        }
        require(close(fd) == 0 && !memcmp(bytes, "ack\n", 5));
    }
};

template<class F>
static Wide measure(const Window &w, size_t cases, Result &result, F run) {
    using namespace std::chrono;
    std::vector<decltype(run(0))> last;
    last.reserve(cases);
    w.toggle("enable\n");
    const auto begin = steady_clock::now();
    for (size_t r = 0; r < w.rounds; ++r) {
        last.clear();
        for (size_t i = 0; i < cases; ++i) last.push_back(run(i));
    }
    const auto end = steady_clock::now();
    w.toggle("disable\n");
    for (const auto &x : last) result.add(x);
    return duration_cast<nanoseconds>(end - begin).count();
}

int main(int argc, char **argv) {
    if (argc != 4 && argc != 5 && argc != 7) return 2;
    const std::string op(argv[1]);
    Window w{std::stoul(argv[3])};
    require(w.rounds && w.rounds <= 1000000);
    Result result;
    if (argc == 5) result.out.open(argv[4], std::ios::binary);
    if (argc == 7) {
        require(!strcmp(argv[4], "--perf-fifo"));
        struct stat st;
        if (!stat(argv[5], &st) && !stat(argv[6], &st)) w.ctl = argv[5], w.ack = argv[6];
    }
    const bool both = op != "reach" && op != "scc" && op != "topo";
    const std::string kind = both ? ".undirected" : op == "topo" ? ".dag" : ".directed";
    const auto cases = read_cases(argv[2] + kind);
    std::vector<Graph> graphs;
    size_t arcs = 0;
    for (auto &c : cases) {
        graphs.push_back(build(c.n, c.edges, both));
        arcs += graphs.back().to.size();
    }
    if (op == "build") std::vector<Graph>().swap(graphs);
    const size_t k = cases.size();
    Wide ns;
    if (op == "build") ns = measure(w, k, result, [&](size_t i) { return build(cases[i].n, cases[i].edges, both); });
    else if (op == "path") ns = measure(w, k, result, [&](size_t i) { return hops(graphs[i], both, cases[i].source, cases[i].last); });
    else if (op == "reach") ns = measure(w, k, result, [&](size_t i) { return reachable(graphs[i], both, cases[i].source, cases[i].miss); });
    else if (op == "dijkstra") ns = measure(w, k, result, [&](size_t i) { return dijkstra(graphs[i], both, cases[i].source, cases[i].far); });
    else if (op == "scc") ns = measure(w, k, result, [&](size_t i) { return strong(graphs[i]); });
    else if (op == "components") ns = measure(w, k, result, [&](size_t i) { return weak(graphs[i], both); });
    else if (op == "topo") ns = measure(w, k, result, [&](size_t i) { return topological(graphs[i]); });
    else return 2;
    if (result.out.is_open()) require(bool(result.out.flush()));
    printf("{\"rounds\":%zu,\"units\":%zu,\"digest\":\"%016lx\",\"kernel_ns\":%lu}\n",
           w.rounds, arcs * w.rounds, result.digest, ns);
}
