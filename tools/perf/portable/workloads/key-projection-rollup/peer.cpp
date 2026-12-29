#include "unordered_dense.h"
#include <algorithm>
#include <bit>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <map>
#include <optional>
#include <stdexcept>
#include <string>
#include <tuple>
#include <vector>

using Word = std::uint64_t;
struct Sale { Word region, quarter, product, units; };
using Sales = std::vector<Sale>;
using Key = std::tuple<Word, Word, Word>;
using Pair = std::pair<Word, Word>;
using Positions = std::vector<Word>;
using Group = std::pair<Pair, Positions>;
using Groups = std::vector<Group>;
using Totals = std::vector<std::pair<Pair, Word>>;
using Index = ankerl::unordered_dense::map<Key, Word>;
static_assert(sizeof(Sale) == 32 && std::endian::native == std::endian::little);

static Word allocations, allocated_bytes;
#ifdef COUNT_ALLOCATIONS
void* operator new(std::size_t n) {
    ++allocations;
    allocated_bytes += n;
    if (void* p = std::malloc(n)) return p;
    throw std::bad_alloc();
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }
#endif

Sales generate(const std::string& kind, Word n) {
    if (kind == "empty") return {};
    if (kind == "duplicate") return {{4,2,7,9}, {4,2,7,9}, {4,2,7,3}};
    if (kind == "overflow") return {{1,3,7,UINT64_MAX}, {5,2,9,1}, {2,3,7,1}};
    if (kind == "regions") return {{0,2,9,120}, {1,2,9,95}};
    Sales rows;
    rows.reserve(n);
    for (Word i = 0; i < n; ++i) {
        const Word p = (i * 65537 + 31) % n;
        Word group, region;
        if (kind == "unique" || kind == "late") {
            group = p;
            region = i % 23;
        } else if (kind == "many") {
            group = p % (n / 256);
            region = p / (n / 256);
        } else if (kind == "skew") {
            group = i % 16 ? 0 : 1 + i / 16;
            region = i;
        } else if (kind == "sparse") {
            group = (p % (n / 8)) * 0x9e3779b97f4a7c15ULL;
            region = p / (n / 8);
        } else if (kind == "runs") {
            group = i / 512;
            region = i % 512;
        } else throw std::runtime_error("unknown profile");
        rows.push_back({region, 1 + group % 4, group >> 2, 1 + (i * 73 + 19) % 997});
    }
    if (kind == "late") rows.back() = rows.at(37);
    return rows;
}

Sales read_rows(const std::string& path) {
    std::ifstream in(path, std::ios::binary | std::ios::ate);
    in.exceptions(std::ios::badbit | std::ios::failbit);
    const auto bytes = in.tellg();
    if (bytes % sizeof(Sale)) throw std::runtime_error("short row");
    Sales rows(bytes / sizeof(Sale));
    in.seekg(0);
    if (!rows.empty()) in.read(reinterpret_cast<char*>(rows.data()), bytes);
    return rows;
}

Word mix(Word h, Word x) { return (h ^ x) * 1099511628211ULL; }

Word project(const Sales& rows) {
    Word h = 0;
    for (auto& s : rows) h = mix(mix(mix(mix(h, s.quarter), s.product), s.region), s.units);
    return h;
}

struct Duplicate { Key key; Word first, second; };
struct Unique { Index index; std::optional<Duplicate> duplicate; };

Unique unique_index(const Sales& rows) {
    Unique out;
    out.index.reserve(rows.size());
    for (Word i = 0; i < rows.size(); ++i) {
        auto& s = rows[i];
        auto [it, added] = out.index.try_emplace(Key{s.quarter, s.product, s.region}, i);
        if (!added) {
            out.duplicate = Duplicate{it->first, it->second, i};
            break;
        }
    }
    return out;
}

template<class Result>
Result collect(const Sales& rows, Word hint, std::optional<Word>& overflow) {
    ankerl::unordered_dense::map<Pair, Word> index;
    index.reserve(hint);
    Result out;
    out.reserve(hint);
    for (Word i = 0; i < rows.size(); ++i) {
        auto& s = rows[i];
        Pair k{s.quarter, s.product};
        auto [it, added] = index.try_emplace(k, out.size());
        if (added) out.emplace_back(k, typename Result::value_type::second_type{});
        auto& v = out[it->second].second;
        if constexpr (std::is_same_v<Result, Groups>) v.push_back(i);
        else if (__builtin_add_overflow(v, s.units, &v)) {
            overflow = i;
            return {};
        }
    }
    return out;
}

void put_key(Positions& log, const Key& k) {
    auto [q,p,r] = k;
    log.insert(log.end(), {q,p,r});
}

template<class Map>
void put_index(Positions& log, const Sales& rows, const Map& index, std::optional<Duplicate> d) {
    if (d) {
        log.push_back(0);
        put_key(log, d->key);
        log.insert(log.end(), {d->first, d->second});
    } else {
        log.insert(log.end(), {1, index.size()});
        for (auto s : rows) log.push_back(index.at({s.quarter, s.product, s.region}));
    }
}

Positions record(const Sales& rows, Word hint, bool reference) {
    Positions log;
    log.reserve(16 + rows.size() * 14);
    for (auto s : rows) log.insert(log.end(), {s.quarter, s.product, s.region, s.units});
    log.push_back(project(rows));
    Groups groups;
    Totals sums;
    std::optional<Word> overflow;
    if (reference) {
        std::map<Key, Word> first;
        std::optional<Duplicate> d;
        std::map<Pair, Positions> sorted;
        for (Word i = 0; i < rows.size(); ++i) {
            auto [region, quarter, product, units] = rows[i];
            sorted[{quarter, product}].push_back(i);
            Key k{quarter, product, region};
            if (!d && first.contains(k)) d = Duplicate{k, first.at(k), i};
            first.emplace(k, i);
        }
        put_index(log, rows, first, d);
        for (auto& [k, ids] : sorted) groups.emplace_back(k, std::move(ids));
        std::sort(groups.begin(), groups.end(), [](auto& a, auto& b) {
            return a.second.front() < b.second.front();
        });
        for (auto& [key, ids] : groups) {
            unsigned __int128 total = 0;
            for (auto i : ids) {
                total += rows[i].units;
                if (total > UINT64_MAX && (!overflow || i < *overflow)) overflow = i;
            }
            sums.emplace_back(key, static_cast<Word>(total));
        }
    } else {
        auto built = unique_index(rows);
        put_index(log, rows, built.index, built.duplicate);
        groups = collect<Groups>(rows, hint, overflow);
        sums = collect<Totals>(rows, hint, overflow);
    }
    log.push_back(groups.size());
    for (auto& [k, ids] : groups) {
        log.insert(log.end(), {k.first, k.second, ids.size()});
        log.insert(log.end(), ids.begin(), ids.end());
    }
    if (overflow) log.insert(log.end(), {0, *overflow});
    else {
        log.insert(log.end(), {1, sums.size()});
        for (auto& [k, sum] : sums) log.insert(log.end(), {k.first, k.second, sum});
    }
    for (auto& [k, ids] : groups) {
        Word h = 0;
        for (auto i : ids) h = mix(h, rows[i].units);
        log.push_back(h);
    }
    return log;
}

void control(const std::string& dir, const char* command) {
    if (dir.empty()) return;
    std::ofstream ctl(dir + "/perf.ctl");
    ctl << command << std::flush;
    std::ifstream ack(dir + "/perf.ack");
    char b[5];
    if (!ctl || !ack.read(b, 5) || std::string(b, 5) != std::string("ack\n\0", 5))
        throw std::runtime_error("perf counter acknowledgement");
}

enum Scope { Project, Build, GroupRows, Sum };

Word run(const Sales& rows, Word hint, Scope scope, Word passes) {
    Word answer = 0;
    for (Word j = 0; j < passes; ++j) {
        asm volatile("" ::: "memory");
        std::optional<Word> overflow;
        switch (scope) {
        case Project: answer += project(rows); break;
        case Build: {
            auto built = unique_index(rows);
            if (built.duplicate) throw std::runtime_error("duplicate");
            answer += built.index.size();
            break;
        }
        case GroupRows: {
            auto g = collect<Groups>(rows, hint, overflow);
            answer += g.size() + g.back().second.size();
            break;
        }
        case Sum: {
            auto t = collect<Totals>(rows, hint, overflow);
            if (overflow) throw std::runtime_error("unit overflow");
            answer += t.size() + t.back().second;
            break;
        }
        }
    }
    return answer;
}

int main(int argc, char** argv) {
    if (argc < 4) return 2;
    std::string mode = argv[1];
    Word hint = std::stoull(argv[3]);
    if (mode == "generate") {
        auto rows = generate(argv[2], hint);
        return std::fwrite(rows.data(), sizeof(Sale), rows.size(), stdout) != rows.size();
    }
    auto rows = read_rows(argv[2]);
    if (mode == "ref" || mode == "log") {
        auto log = record(rows, hint, mode == "ref");
        return std::fwrite(log.data(), sizeof(Word), log.size(), stdout) != log.size();
    }
    if (argc < 5) return 2;
    Scope scope = mode == "project" ? Project : mode == "unique" ? Build :
                  mode == "group" ? GroupRows : mode == "sum" ? Sum : throw std::runtime_error("scope");
    Word passes = std::stoull(argv[4]);
    std::string dir = argc > 5 ? argv[5] : "";
    control(dir, "enable\n");
    allocations = allocated_bytes = 0;
    using Clock = std::chrono::steady_clock;
    auto start = Clock::now();
    auto answer = run(rows, hint, scope, passes);
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
    Word count = allocations, bytes = allocated_bytes;
    control(dir, "disable\n");
#ifdef COUNT_ALLOCATIONS
    std::printf("{\"ops\":%lu,\"kernel_ns\":%ld,\"answer\":\"%016lx\",\"allocations\":%lu,\"allocated_bytes\":%lu}\n",
                rows.size() * passes, ns, answer, count, bytes);
#else
    std::printf("{\"ops\":%lu,\"kernel_ns\":%ld,\"answer\":\"%016lx\"}\n", rows.size() * passes, ns, answer);
#endif
}
