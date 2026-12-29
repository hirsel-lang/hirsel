#include "trace.hpp"
#include <ankerl/unordered_dense.h>
#include <bit>
#include <chrono>
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <immintrin.h>
#include <new>
#include <optional>
#include <utility>

#ifdef TRACK_ALLOCATIONS
struct alignas(std::max_align_t) Block { std::size_t n; };
static Word live, allocations, peak, requested;
void* operator new(std::size_t bytes) {
    auto p = static_cast<Block*>(std::malloc(sizeof(Block) + bytes));
    if (!p) throw std::bad_alloc();
    p->n = bytes;
    live += bytes;
    requested += bytes;
    peak = std::max(peak, live);
    ++allocations;
    return p + 1;
}
void operator delete(void* ptr) noexcept {
    if (!ptr) return;
    auto p = static_cast<Block*>(ptr) - 1;
    live -= p->n;
    std::free(p);
}
void operator delete(void* ptr, std::size_t) noexcept { ::operator delete(ptr); }
#endif

template<bool wrap>
static inline Word count(Word n, Word stamp, Word first) {
    Word add = stamp >= first;
    if constexpr (wrap) return n + add;
    Word result;
    if (__builtin_add_overflow(n, add, &result)) std::abort();
    return result;
}

template<bool packed>
struct Table {
    ankerl::unordered_dense::map<std::string, Word> index;
    Words column;

    void reserve(Word n) {
        index.reserve(n);
        if constexpr (packed) column.reserve(n);
    }

    Word upsert(const std::string& k, Word stamp) {
        if constexpr (packed) {
            auto [it, fresh] = index.try_emplace(k, column.size());
            if (!fresh) return std::exchange(column[it->second], stamp);
            column.push_back(stamp);
            return missing;
        } else {
            auto old = lookup(k);
            index.insert_or_assign(k, stamp);
            return old;
        }
    }

    Word lookup(const std::string& k) const {
        auto it = index.find(k);
        if (it == index.end()) return missing;
        if constexpr (packed) return column[it->second];
        return it->second;
    }

    Word erase(const std::string& k) {
        auto it = index.find(k);
        if (it == index.end()) return missing;
        auto old = it->second;
        if constexpr (packed) {
            // unordered_dense also fills the erased position with the last pair.
            auto pos = it->second;
            old = column[pos];
            column[pos] = column.back();
            column.pop_back();
            std::prev(index.end())->second = pos;
        }
        index.erase(it);
        return old;
    }

    template<bool wrap>
    Word active(Word first, bool scalar) const {
        Word n = 0;
        if constexpr (packed) {
            if (!scalar) {
                const auto sign = _mm256_set1_epi64x(INT64_MIN);
                auto edge = _mm256_xor_si256(sign, _mm256_set1_epi64x(first));
                const auto blocks = column.size() / 4;
                Word expired = 0;
                for (std::size_t i = 0; i < blocks; ++i) {
                    auto v = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(column.data() + 4 * i));
                    auto below = _mm256_cmpgt_epi64(edge, _mm256_xor_si256(v, sign));
                    unsigned m = _mm256_movemask_pd(_mm256_castsi256_pd(below));
                    if (__builtin_add_overflow(expired, std::popcount(m), &expired)) std::abort();
                }
                for (auto i = blocks * 4; i < column.size(); ++i)
                    if (__builtin_add_overflow(expired, column[i] < first, &expired)) std::abort();
                if (__builtin_sub_overflow(column.size(), expired, &n)) std::abort();
                return n;
            }
            for (auto stamp : column) n = count<wrap>(n, stamp, first);
        } else {
            for (const auto& entry : index) n = count<wrap>(n, entry.second, first);
        }
        return n;
    }

    void verify(const std::string& row, const Names& names) const {
        Words final, values;
        for (const auto& name : names) final.push_back(lookup(name));
        if constexpr (packed) values = column;
        else for (const auto& entry : index) values.push_back(entry.second);
        std::sort(values.begin(), values.end());
        final.insert(final.end(), values.begin(), values.end());
        require(final == read_words(row + ".final"), row + " final map or live column");
    }
};

static void control(const std::string& dir, const char* command) {
    if (dir.empty()) return;
    std::ofstream(dir + "/perf.ctl") << command << '\n';
    char ack[5];
    std::ifstream in(dir + "/perf.ack");
    if (!in.read(ack, sizeof(ack)) || std::memcmp(ack, "ack\n\0", 5)) std::abort();
}

template<bool packed>
static void run(const std::string& scenario, const std::string& dir, bool check) {
    using Clock = std::chrono::steady_clock;
    const bool by_id = scenario == "lookup-id", wrap = scenario == "scans-wrap";
    const bool scalar = wrap || scenario == "scans-scalar";
    const std::string row = by_id ? "lookup" : scalar ? "scans" : scenario;
    const bool replay = row == "replay" || row == "boundary" || row == "empty";
    std::ifstream file("names.txt");
    Names names;
    for (std::string name; std::getline(file, name);) names.push_back(name);
    require(names.size() == users * 2, "names.txt");
    auto ops = read_words(row + ".trace");
    auto base = replay ? Words{} : read_words("base.trace");
    Words output(ops.size());
    std::vector<const Word*> held;
#ifdef TRACK_ALLOCATIONS
    auto baseline = live;
    peak = live;
    allocations = requested = 0;
#endif
    std::optional<Table<packed>> table;
    if (!replay) {
        table.emplace();
        table->reserve(users);
        for (auto op : base) table->upsert(names[key(op)], tick(op));
        if (by_id) {
            held.reserve(names.size());
            for (const auto& name : names) {
                auto it = table->index.find(name);
                held.push_back(it == table->index.end() ? nullptr :
                    packed ? &table->column[it->second] : &it->second);
            }
        }
    }
#ifdef TRACK_ALLOCATIONS
    auto before = allocations;
#endif
    control(dir, "enable");
    auto start = Clock::now();
    if (replay) table.emplace();
    auto& t = *table;
    for (std::size_t i = 0; i < ops.size(); ++i) {
        Word op = ops[i], k = key(op), now = tick(op);
        switch (kind(op)) {
        case put: output[i] = t.upsert(names[k], now); break;
        case get: output[i] = by_id ? (held[k] ? *held[k] : missing) : t.lookup(names[k]); break;
        case remove_key: output[i] = t.erase(names[k]); break;
        case scan: {
            auto first = now > 299 ? now - 299 : 0;
            output[i] = wrap ? t.template active<true>(first, true) : t.template active<false>(first, scalar);
            break;
        }
        }
    }
    if (replay && !check) table.reset();
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
    control(dir, "disable");
#ifdef TRACK_ALLOCATIONS
    std::cerr << "table_allocations=" << allocations << " kernel_allocations=" << allocations - before
              << " peak_bytes=" << peak - baseline << " allocated_bytes=" << requested << '\n';
#endif
    require(output == read_words(row + ".answers"), row + " event responses");
    if (check) table->verify(row, names);
    Word total = 0;
    for (auto x : output) if (x != missing) total += x;
    std::cout << "{\"ops\":" << ops.size() << ",\"sum\":" << total << ",\"kernel_ns\":" << ns << "}\n";
}

int main(int argc, char** argv) {
    require(argc == 4 || argc == 5, "check|run packed|pair scenario [perf directory]");
    std::string dir = argc == 5 && std::filesystem::exists(std::string(argv[4]) + "/perf.ctl") ? argv[4] : "";
    std::filesystem::current_path(std::filesystem::absolute(argv[0]).parent_path());
    bool check = std::string(argv[1]) == "check";
    if (std::string(argv[2]) == "packed") run<true>(argv[3], dir, check);
    else if (std::string(argv[2]) == "pair") run<false>(argv[3], dir, check);
    else throw std::runtime_error("unknown peer");
}
