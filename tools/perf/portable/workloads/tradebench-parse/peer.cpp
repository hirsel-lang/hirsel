#include <chrono>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

namespace {
constexpr uint64_t P = 1099511628211ULL;
constexpr uint64_t H0 = 14695981039346656037ULL;
constexpr uint32_t FNV0 = 2166136261U;
constexpr uint32_t FNVP = 16777619U;

inline uint32_t fnv20(const uint8_t* p) {
    uint32_t h = FNV0;
    for (unsigned i = 0; i < 20; ++i) h = (h ^ p[i]) * FNVP;
    return h;
}
inline uint64_t mix(uint64_t h, uint64_t x) { return (h ^ x) * P; }
inline void put32(uint8_t* p, uint32_t x) {
    p[0] = static_cast<uint8_t>(x); p[1] = static_cast<uint8_t>(x >> 8);
    p[2] = static_cast<uint8_t>(x >> 16); p[3] = static_cast<uint8_t>(x >> 24);
}
inline uint32_t get32(const uint8_t* p) {
    return static_cast<uint32_t>(p[0]) | (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) | (static_cast<uint32_t>(p[3]) << 24);
}
inline uint64_t parse_n(const char* s) {
    if (!s || !*s) return 0;
    char* end = nullptr; const auto v = std::strtoull(s, &end, 10);
    return end && *end == '\0' ? static_cast<uint64_t>(v) : 0;
}
}

int main(int argc, char** argv) {
    if (argc < 2 || std::string(argv[1]) != "parse") {
        std::fprintf(stderr, "expected parse\n"); return 2;
    }
    const uint64_t n = argc >= 3 ? parse_n(argv[2]) : 1000000ULL;
    const auto start = std::chrono::steady_clock::now();
    std::vector<uint8_t> buf(static_cast<size_t>(n) * 24U);
    for (uint64_t i = 0; i < n; ++i) {
        auto* p = buf.data() + static_cast<size_t>(i) * 24U;
        const uint64_t typ0 = i % 5U == 0 ? 2U : 1U;
        const uint64_t typ = i % 13U == 12 ? 0U : typ0;
        const uint64_t side = i & 1U;
        const uint64_t sym = ((i * 2654435761ULL) >> 16) % 8U;
        uint64_t price = 100000U + sym * 10000U + ((i * 1103515245ULL >> 16) % 256U);
        uint64_t qty = 1U + ((i * 3266489917ULL >> 16) % 1000U);
        if (i % 19U == 18U) price = 0;
        if (i % 17U == 16U) qty = 0;
        p[0] = static_cast<uint8_t>(typ); p[1] = static_cast<uint8_t>(side);
        p[2] = static_cast<uint8_t>(sym); p[3] = 0;
        put32(p + 4, static_cast<uint32_t>(i)); put32(p + 8, static_cast<uint32_t>(price));
        put32(p + 12, static_cast<uint32_t>(qty));
        put32(p + 16, static_cast<uint32_t>((i * 2246822519ULL >> 16) % 256U));
        uint32_t c = fnv20(p); if (i % 10U == 9) ++c; put32(p + 20, c);
    }
    uint64_t accepted = 0, rejected = 0, newc = 0, cancelc = 0, h = H0;
    for (uint64_t i = 0; i < n; ++i) {
        const auto* p = buf.data() + static_cast<size_t>(i) * 24U;
        const uint32_t typ = p[0], side = p[1], sym = p[2], oid = get32(p + 4);
        const uint32_t price = get32(p + 8), qty = get32(p + 12), acct = get32(p + 16);
        const bool ok = fnv20(p) == get32(p + 20) && (typ == 1 || typ == 2) && side <= 1 &&
                        sym < 8 && acct < 256 && qty >= 1 && qty <= 1000 &&
                        price >= 100000 && price <= 170255;
        if (!ok) { ++rejected; continue; }
        ++accepted; if (typ == 1) ++newc; else ++cancelc;
        h = mix(h, typ); h = mix(h, side); h = mix(h, sym); h = mix(h, acct);
        h = mix(h, oid); h = mix(h, price); h = mix(h, qty);
    }
    const auto ns = static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now() - start).count());
    std::printf("{\"op\":\"parse\",\"messages\":%" PRIu64
                ",\"accepted\":%" PRIu64 ",\"rejected\":%" PRIu64
                ",\"new\":%" PRIu64 ",\"cancel\":%" PRIu64
                ",\"checksum\":%" PRIu64 ",\"work\":%" PRIu64
                ",\"kernel_ns\":%" PRIu64 "}\n",
                n, accepted, rejected, newc, cancelc, h, n, ns);
}
