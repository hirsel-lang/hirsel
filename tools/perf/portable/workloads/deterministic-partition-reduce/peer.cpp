#include <oneapi/tbb/blocked_range.h>
#include <oneapi/tbb/global_control.h>
#include <oneapi/tbb/parallel_for.h>
#include <oneapi/tbb/parallel_reduce.h>
#include <algorithm>
#include <array>
#include <bit>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
#include <unistd.h>

namespace tbb = oneapi::tbb;
using U = uint64_t;
using Range = tbb::blocked_range<size_t>;
constexpr size_t block = 4096;
constexpr size_t max_parts = 4;
constexpr size_t sizes[] = {4095, 4096, 4097, 4194304};

struct Columns {
    std::vector<uint8_t> key;
    std::vector<uint32_t> micros;
    std::vector<double> weight;
    Columns(size_t n, bool hot) : key(n), micros(n), weight(n) {
        for (size_t i = 0; i < n; ++i) {
            key[i] = hot && (i & 15) ? 7 : uint8_t((i * 2654435761ULL + 12345) >> 24);
            micros[i] = (i * 48271 + (i >> 7) * 97 + 17) % 1000003;
            weight[i] = double(micros[i]) / 10.0;
        }
    }
};

struct Report {
    U count[256]{}, sum[256]{};
    double weight = 0;
    template<bool fp> void fold(const Columns& c, size_t lo, size_t hi) {
        for (size_t i = lo; i < hi; ++i) {
            auto k = c.key[i];
            ++count[k];
            sum[k] += c.micros[i];
            if constexpr(fp) weight += c.weight[i];
        }
    }
    void merge(const Report& b) {
        for (size_t i = 0; i < 256; ++i) {
            count[i] += b.count[i];
            sum[i] += b.sum[i];
        }
        weight += b.weight;
    }
};

Report fixed(const Columns& c) {
    const auto n = c.key.size();
    const auto blocks = (n + block - 1) / block;
    const auto parts = std::min(max_parts, blocks);
    std::array<Report, max_parts> partials;
    tbb::parallel_for(size_t{0}, parts, [&](size_t i) {
        const auto first = (blocks / parts) * i + std::min(i, blocks % parts);
        const auto end = first + blocks / parts + (i < blocks % parts);
        partials[i].fold<true>(c, first * block, std::min(n, end * block));
    });
    Report out;
    for (size_t i = 0; i < parts; ++i) out.merge(partials[i]);
    return out;
}

struct IntegerBody {
    const Columns& c;
    Report out;
    explicit IntegerBody(const Columns& columns) : c(columns) {}
    IntegerBody(IntegerBody& other, tbb::split) : c(other.c) {}
    void operator()(Range r) { out.fold<false>(c, r.begin(), r.end()); }
    void join(const IntegerBody& right) { out.merge(right.out); }
};

Report integer(const Columns& c) {
    IntegerBody body(c);
    tbb::parallel_deterministic_reduce(Range(0, c.key.size(), block), body);
    return body.out;
}

Report reference(const Columns& c, bool fp) {
    Report r;
    double part = 0;
    size_t n = c.key.size();
    for (size_t i = 0; i < n; ++i) {
        r.count[c.key[i]]++;
        r.sum[c.key[i]] += c.micros[i];
        if (fp) {
            part += c.weight[i];
            if ((i + 1) % (n == 4194304 ? 1048576 : 4096) == 0 || i + 1 == n) {
                r.weight += part;
                part = 0;
            }
        }
    }
    return r;
}

void check(const Report& a, const Report& b) {
    if (memcmp(a.count, b.count, sizeof a.count) || memcmp(a.sum, b.sum, sizeof a.sum)
        || std::bit_cast<U>(a.weight) != std::bit_cast<U>(b.weight)) {
        fputs("wrong count, total or weight bits\n", stderr);
        std::exit(1);
    }
}

void write_report(const Report& r) {
    fwrite(r.count, sizeof r.count, 1, stdout);
    fwrite(r.sum, sizeof r.sum, 1, stdout);
    fwrite(&r.weight, sizeof r.weight, 1, stdout);
}

void toggle(const char *command) {
    FILE *f = fopen("perf.ctl", "w");
    if (!f || fputs(command, f) < 0 || fclose(f)) std::exit(3);
    f = fopen("perf.ack", "r");
    char ack[5];
    if (!f || fread(ack, 1, sizeof ack, f) != sizeof ack || memcmp(ack, "ack\n", 5) || fclose(f))
        std::exit(3);
}

int main(int argc, char **argv) {
    static_assert(std::endian::native == std::endian::little);
    if (argc < 2) return 2;
    std::string mode(argv[1]);
    if (mode == "oracle") {
        for (bool hot : {false, true}) for (size_t n : sizes) {
            Columns c(n, hot);
            for (bool fp : {true, false}) {
                auto want = reference(c, fp);
                for (int w : {1, 2, 4}) {
                    tbb::global_control cap(tbb::global_control::max_allowed_parallelism, w);
                    for (int k = 0; k < 3; ++k)
                        check(fp ? fixed(c) : integer(c), want);
                }
                write_report(want);
            }
        }
        return ferror(stdout) != 0;
    }
    if (argc < 4) return 2;
    const auto n = std::stoull(argv[2]);
    Columns c(n, std::string(argv[3]) == "hot");
    if (mode == "corpus") {
        fwrite(c.key.data(), 1, n, stdout);
        fwrite(c.micros.data(), 4, n, stdout);
        fwrite(c.weight.data(), 8, n, stdout);
        return ferror(stdout) != 0;
    }
    if (argc < 6 || (mode != "fixed" && mode != "integer")) return 2;
    const int workers = std::stoi(argv[4]);
    const int calls = std::stoi(argv[5]);
    tbb::global_control cap(tbb::global_control::max_allowed_parallelism, workers);
    auto run = mode == "fixed" ? fixed : integer;
    auto last = run(c);
    bool gated = access("perf.ctl", F_OK) == 0;
    U token = 0;
    if (gated) toggle("enable\n");
    auto begin = std::chrono::steady_clock::now();
    for (int k = 0; k < calls; ++k) {
        last = run(c);
        token += last.count[k & 255] + last.sum[k & 255];
    }
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now() - begin).count();
    if (gated) toggle("disable\n");
    check(last, reference(c, mode == "fixed"));
    printf("{\"calls\":%d,\"rows\":%llu,\"kernel_ns\":%lld,\"token\":\"%llu\",\"bits\":\"%llu\"}\n",
        calls, n * calls, (long long)ns, (unsigned long long)token,
        (unsigned long long)std::bit_cast<U>(last.weight));
}
