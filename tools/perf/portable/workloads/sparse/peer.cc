#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <stdexcept>
#include <string>
#include <sys/stat.h>
#include <unistd.h>
#include <vector>

using Word = uint32_t;
using Words = std::vector<Word>;
using Reals = std::vector<double>;
constexpr unsigned steps = 4;

struct Matrix {
    Words row, col, val;
    size_t n() const { return row.size() - 1; }
    Word degree(size_t k) const { return row[k + 1] - row[k]; }
};

#include "third_party/gapbs/kernels.h"
#include "third_party/graphblas/product.h"

static void require(bool test) {
    if (!test) throw std::runtime_error("invalid input, result or perf control");
}

static Matrix read_matrix(const std::string &path, Word &root, bool weights) {
    std::ifstream in;
    in.exceptions(std::ios::failbit | std::ios::badbit);
    in.open(path, std::ios::binary);
    Word n;
    in.read(reinterpret_cast<char *>(&n), 4);
    in.read(reinterpret_cast<char *>(&root), 4);
    require(n <= 2097152 && root < n);
    Matrix a;
    a.row.resize(n + 1);
    in.read(reinterpret_cast<char *>(a.row.data()), 4 * (n + 1));
    require(!a.row[0] && a.row.back() <= 20000000 && std::is_sorted(a.row.begin(), a.row.end()));
    a.col.resize(a.row.back());
    in.read(reinterpret_cast<char *>(a.col.data()), 4 * a.col.size());
    require(in.peek() == EOF);
    for (size_t u = 0; u < n; ++u)
        for (size_t k = a.row[u]; k < a.row[u + 1]; ++k)
            require(a.col[k] < n && (k == a.row[u] || a.col[k - 1] < a.col[k]));
    if (weights) {
        a.val.resize(a.col.size());
        for (size_t k = 0; k < a.col.size(); ++k) a.val[k] = 1 + k % 7;
    }
    return a;
}

struct Result {
    uint64_t digest = 14695981039346656037ull;
    Words dump;
    const char *path;
    explicit Result(const char *file) : path(file) {}
    void word(Word x) {
        digest = (digest ^ x) * 1099511628211ull;
        if (path) dump.push_back(x);
    }
    void wide(uint64_t x) {
        word(x);
        word(x >> 32);
    }
    void words(const Words &xs) {
        for (Word x : xs) word(x);
    }
    void product(const Matrix &c) {
        words(c.row);
        std::vector<std::pair<Word, Word>> entries;
        for (size_t u = 0; u < c.n(); ++u) {
            entries.clear();
            for (size_t k = c.row[u]; k < c.row[u + 1]; ++k) {
                if (path) entries.emplace_back(c.col[k], c.val[k]);
                else { word(c.col[k]); word(c.val[k]); }
            }
            if (!path) continue;
            std::sort(entries.begin(), entries.end());
            for (size_t i = 0; i < entries.size(); ++i) {
                require(entries[i].second && (!i || entries[i-1].first != entries[i].first));
                word(entries[i].first);
                word(entries[i].second);
            }
        }
    }
    void save() const {
        if (!path) return;
        std::ofstream out;
        out.exceptions(std::ios::failbit | std::ios::badbit);
        out.open(path, std::ios::binary);
        out.write(reinterpret_cast<const char *>(dump.data()), dump.size() * sizeof(Word));
        out.close();
    }
};

struct Window {
    size_t rounds;
    const char *ctl = nullptr, *ack = nullptr;
    Window(int argc, char **argv) : rounds(std::stoul(argv[3])) {
        require(rounds && rounds <= 1000000);
        if (argc == 7) {
            require(!strcmp(argv[4], "--perf-fifo"));
            struct stat st;
            if (!stat(argv[5], &st) && !stat(argv[6], &st)) {
                ctl = argv[5];
                ack = argv[6];
            }
        }
    }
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
    template<class F> uint64_t measure(F f) const {
        using namespace std::chrono;
        toggle("enable\n");
        auto begin = steady_clock::now();
        for (size_t r = 0; r < rounds; ++r) {
            f();
            asm volatile("" ::: "memory");
        }
        auto end = steady_clock::now();
        toggle("disable\n");
        return duration_cast<nanoseconds>(end - begin).count();
    }
};

int main(int argc, char **argv) {
    if (argc != 4 && argc != 5 && argc != 7) return 2;
    std::string op(argv[1]), path(argv[2]);
    Window window(argc, argv);
    Result result(argc == 5 ? argv[4] : nullptr);
    bool product = op == "dense" || op == "hash";
    Word root;
    Matrix a = read_matrix(path, root, product || op == "spmv");
    size_t n = a.n(), units = a.col.size();
    uint64_t ns;
    if (op == "spmv") {
        Words x(n), y(n);
        for (size_t i = 0; i < n; ++i) x[i] = 1 + i % 251;
        ns = window.measure([&] { spmv(a, x, y); });
        result.words(y);
    } else if (op == "pagerank") {
        Reals rank(n), degree(n), outgoing(n);
        for (size_t i = 0; i < n; ++i) degree[i] = std::max(1u, a.degree(i));
        ns = window.measure([&] { pagerank(a, degree, rank, outgoing); });
        units *= steps;
        for (double score : rank) {
            uint64_t bits;
            memcpy(&bits, &score, sizeof bits);
            result.wide(bits);
        }
    } else if (op == "bfs") {
        Search s(n);
        ns = window.measure([&] { bfs(a, root, s); });
        result.words(s.depth);
    } else if (op == "triangles") {
        uint64_t total = 0;
        ns = window.measure([&] { total += triangles(a); });
        result.wide(total);
    } else if (op == "build") {
        Words row(n + 1), col(units), cursor(n), dst;
        dst.reserve(units);
        for (size_t v = 0; v < n; ++v) dst.insert(dst.end(), a.degree(v), v);
        ns = window.measure([&] { scatter(a.col, dst, row, cursor, col); });
        require(row == a.row && col == a.col);
        result.words(row);
        result.words(col);
    } else if (product) {
        Matrix b = read_matrix(path + ".b", root, true), c;
        require(b.n() == n);
        units = 0;
        for (Word k : a.col) units += b.degree(k);
        const bool hashed = op == "hash";
        ns = window.measure([&] { c = hashed ? hash_product(a, b) : dense_product(a, b); });
        result.product(c);
    } else return 2;
    result.save();
    printf("{\"rounds\":%zu,\"units\":%zu,\"digest\":\"%016lx\",\"kernel_ns\":%lu}\n",
           window.rounds, units * window.rounds, result.digest, ns);
    return 0;
}
