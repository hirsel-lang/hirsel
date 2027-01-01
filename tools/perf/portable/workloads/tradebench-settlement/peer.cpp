#include <algorithm>
#include <array>
#include <charconv>
#include <chrono>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <string_view>
#include <vector>

namespace {
constexpr uint64_t accounts = 4096;
constexpr uint64_t batch = 65536;
constexpr uint64_t fee_account = accounts - 1;

struct Totals {
    uint64_t accepted = 0;
    uint64_t duplicates = 0;
    uint64_t insufficient = 0;
    uint64_t self = 0;
    uint64_t postings = 0;
    uint64_t netted = 0;
    uint64_t checksum = 14695981039346656037ULL;
};

template <bool with_fees>
Totals settle(uint64_t n) {
    constexpr uint64_t users = with_fees ? fee_account : accounts;
    std::array<int64_t, accounts> balances;
    balances.fill(with_fees ? 1000000LL : 1000000000000LL);
    std::array<int64_t, accounts> pending{};
    std::vector<uint8_t> seen(with_fees ? n : 0);
    Totals result;
    for (uint64_t i = 0; i < n;) {
        const auto limit = i + std::min(n - i, batch);
        for (; i < limit; ++i) {
            if constexpr (with_fees) {
                const auto id = (i % 23 == 22) ? i - 1 : i;
                if (seen[id]) {
                    ++result.duplicates;
                    continue;
                }
                seen[id] = 1;
            }
            const auto buyer = ((i * 2654435761ULL + 17) >> 16) % users;
            auto seller = ((i * 2246822519ULL + 37) >> 16) % users;
            const int64_t value = 1 + ((i * 1103515245ULL + 12345) >> 16) % 1000000;
            if constexpr (with_fees) {
                if (buyer == seller) {
                    ++result.self;
                    continue;
                }
                const auto fee = value / 1000;
                const auto debit = value + fee;
                if (balances[buyer] + pending[buyer] < debit) {
                    ++result.insufficient;
                    continue;
                }
                pending[buyer] -= debit;
                pending[fee_account] += fee;
                ++result.accepted;
            } else {
                if (buyer == seller) seller = (seller + 1) % users;
                pending[buyer] -= value;
            }
            pending[seller] += value;
        }
        for (uint64_t a = 0; a < accounts; ++a) {
            const auto change = pending[a];
            if (change == 0) continue;
            balances[a] += change;
            pending[a] = 0;
            ++result.postings;
            if (change > 0) result.netted += static_cast<uint64_t>(change);
        }
    }
    for (auto value : balances) {
        result.checksum = (result.checksum ^ static_cast<uint64_t>(value)) * 1099511628211ULL;
    }
    return result;
}
}

int main(int argc, char** argv) {
    const std::string_view op = argc > 1 ? argv[1] : "";
    if (op != "settle" && op != "settle2") return 2;
    uint64_t n = 5000000;
    if (argc > 2) {
        const std::string_view arg(argv[2]);
        const auto end = arg.data() + arg.size();
        const auto parsed = std::from_chars(arg.data(), end, n);
        if (parsed.ec != std::errc{} || parsed.ptr != end) return 2;
    }
    const auto start = std::chrono::steady_clock::now();
    const auto t = op == "settle" ? settle<false>(n) : settle<true>(n);
    const auto elapsed = std::chrono::steady_clock::now() - start;
    const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(elapsed).count();
    std::printf("{\"op\":\"%s\",\"messages\":%" PRIu64, argv[1], n);
    if (op == "settle2") {
        std::printf(",\"accepted\":%" PRIu64 ",\"rejected\":%" PRIu64
                    ",\"duplicates\":%" PRIu64 ",\"insufficient\":%" PRIu64 ",\"self\":%" PRIu64,
                    t.accepted, t.duplicates + t.insufficient + t.self,
                    t.duplicates, t.insufficient, t.self);
    }
    std::printf(",\"postings\":%" PRIu64 ",\"netted\":%" PRIu64 ",\"checksum\":%" PRIu64
                ",\"work\":%" PRIu64 ",\"kernel_ns\":%" PRIu64 "}\n",
                t.postings, t.netted, t.checksum, n, static_cast<uint64_t>(ns));
}
