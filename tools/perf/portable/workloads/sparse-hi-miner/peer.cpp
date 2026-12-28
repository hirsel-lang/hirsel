#include "third_party/entt/entt/entity/sparse_set.hpp"
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <string>
#include <unordered_map>
#include <vector>

class HierarchicalBitset {
    std::vector<std::uint64_t> words;
public:
    void insert(std::uint64_t bit) {
        const std::size_t word = static_cast<std::size_t>(bit >> 6);
        if (word >= words.size()) words.resize(word + 1, 0);
        words[word] |= std::uint64_t{1} << (bit & 63);
    }
    template<class F> void each(F f) const {
        for (std::size_t wi = 0; wi < words.size(); ++wi) {
            auto word = words[wi];
            while (word) {
                const unsigned bit = static_cast<unsigned>(__builtin_ctzll(word));
                f((static_cast<std::uint64_t>(wi) << 6) + bit);
                word &= word - 1;
            }
        }
    }
    static std::uint64_t common3(const HierarchicalBitset& a, const HierarchicalBitset& b,
                                 const HierarchicalBitset& c) {
        std::uint64_t count = 0;
        const std::size_t n = std::min({a.words.size(), b.words.size(), c.words.size()});
        for (std::size_t i = 0; i < n; ++i) count += __builtin_popcountll(a.words[i] & b.words[i] & c.words[i]);
        return count;
    }
};

static std::pair<std::uint64_t, std::uint64_t> sparse_churn(std::uint64_t passes) {
    entt::sparse_set set;
    std::unordered_map<std::uint32_t, std::uint64_t> values;
    values.reserve(8192);
    std::vector<std::uint32_t> dense;
    dense.reserve(8192);
    std::uint64_t checksum = 0;
    for (std::uint64_t i = 0; i < passes; ++i) {
        const auto id = static_cast<std::uint32_t>((i * 7919) % 1048576);
        const entt::entity e{id};
        if (!set.contains(e)) { set.push(e); dense.push_back(id); }
        values[id] = i;
        if (i % 3 == 0) {
            const auto old = static_cast<std::uint32_t>((i * 3571) % 1048576);
            const entt::entity oe{old};
            if (set.contains(oe)) {
                set.erase(oe);
                auto pos = std::find(dense.begin(), dense.end(), old);
                *pos = dense.back();
                dense.pop_back();
                values.erase(old);
            }
        }
        if (i % 16 == 0) {
            for (auto id : dense) checksum += values[id];
        }
    }
    for (std::uint64_t i = 0; i < passes; ++i) {
        const auto id = static_cast<std::uint32_t>((i * 104729) % 1048576);
        if (set.contains(entt::entity{id})) checksum += id;
    }
    return {set.size(), checksum};
}

static std::pair<std::uint64_t, std::uint64_t> bitset_intersection(std::uint64_t passes) {
    HierarchicalBitset a, b, c;
    for (std::uint64_t i = 0; i < 512; ++i) {
        a.insert(i * 4093); b.insert(i * 4093 + i % 5); c.insert(i * 4093);
    }
    std::uint64_t count = 0, checksum = 0;
    for (std::uint64_t pass = 0; pass < passes; ++pass) {
        a.each([&](std::uint64_t bit) { checksum += bit; ++count; });
        const std::uint64_t common = HierarchicalBitset::common3(a, b, c);
        count += common;
        a.each([&](std::uint64_t bit) { if (bit % 4093 == 0 && ((bit / 4093) % 5 == 0)) checksum += bit; });
    }
    return {count, checksum};
}

int main(int argc, char** argv) {
    const bool perturb = argc > 2 && std::string(argv[2]) == "--perturb";
    const std::uint64_t passes = argc > 1 ? std::strtoull(argv[1], nullptr, 10) : 50000;
    const auto start = std::chrono::steady_clock::now();
    auto [dense, sparse_sum] = sparse_churn(passes);
    auto [common, bit_sum] = bitset_intersection(passes / 10 + 1);
    const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start).count();
    if (perturb) ++common;
    std::printf("{\"units\":%llu,\"dense\":%llu,\"common\":%llu,\"checksum\":%llu,\"kernel_ns\":%lld}\n",
        (unsigned long long)passes, (unsigned long long)dense, (unsigned long long)common,
        (unsigned long long)(sparse_sum + bit_sum), (long long)ns);
}
