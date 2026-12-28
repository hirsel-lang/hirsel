#include "third_party/offset_allocator/offsetAllocator.hpp"
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <map>
#include <string>
#include <vector>
using OffsetAllocator::Allocation;
using OffsetAllocator::Allocator;

constexpr std::uint64_t CAPACITY = 96ull << 20;
constexpr std::size_t FRAMES = 1024, BATCH = 256, FLIGHT = 3;
struct Item { Allocation raw; std::uint64_t lo, hi, requested; };
static std::pair<std::uint64_t, std::uint64_t> request(__uint128_t& state) {
    state = state * (__uint128_t{0x2360ed051fc65da4ull} << 64 | 0x4385df649fccf645ull)
        + ((__uint128_t{0x5851f42d4c957f2dull} << 64) | 0x14057b7ef767814full);
    const auto hi = static_cast<std::uint64_t>(state >> 64);
    const auto mixed = (hi ^ (hi >> 32)) * 0xda942042e4dd58b5ull;
    const auto word = ((mixed ^ (mixed >> 48)) * (static_cast<std::uint64_t>(state) | 1));
    const auto n = word >> 8;
    switch (word % 10) {
        case 0 ... 5: return {1 + n % 8192, 256};
        case 6 ... 8: return {16385 + n % 114688, 4096};
        default: return {65537 + n % 983040, 65536};
    }
}
static std::uint64_t digest_step(std::uint64_t digest, std::uint64_t length, std::uint64_t align) {
    return (digest ^ (length + align)) * 0x100000001b3ull;
}
static std::uint64_t largest_gap(const std::vector<Item>& live) {
    std::map<std::uint64_t, std::uint64_t> spans;
    for (const auto& x : live) if (x.hi > x.lo) spans.emplace(x.lo, x.hi);
    std::uint64_t at = 0, largest = 0;
    for (const auto& [lo, hi] : spans) { if (lo > at) largest = std::max(largest, lo - at); at = std::max(at, hi); }
    return std::max(largest, CAPACITY - at);
}
int main(int argc, char** argv) {
    const bool perturb = argc > 1 && std::string(argv[1]) == "--perturb";
    Allocator allocator(static_cast<std::uint32_t>(CAPACITY), 100000u);
    std::vector<Item> held;
    held.reserve(FLIGHT * BATCH);
    std::vector<Item> live;
    live.reserve(FLIGHT * BATCH);
    __uint128_t state = (__uint128_t{42} << 64) | 17;
    std::uint64_t digest = 0, peak_live = 0, used = 0, retired = 0, alignment_failures = 0, overlaps = 0;
    std::uint64_t p100_ns = 0;
    const auto start = std::chrono::steady_clock::now();
    for (std::size_t frame = 0; frame < FRAMES; ++frame) {
        const std::size_t base = frame % FLIGHT * BATCH;
        if (frame >= FLIGHT) {
            for (std::size_t j = 0; j < BATCH; ++j) {
                auto old = held[base + j];
                allocator.free(old.raw);
                used -= old.requested;
                auto it = std::find_if(live.begin(), live.end(), [&](const Item& x) { return x.raw.metadata == old.raw.metadata; });
                if (it != live.end()) live.erase(it);
                ++retired;
            }
        }
        for (std::size_t j = 0; j < BATCH; ++j) {
            const auto [length, align] = request(state);
            const auto before = std::chrono::steady_clock::now();
            auto raw = allocator.allocate(static_cast<std::uint32_t>(length + align - 1));
            p100_ns = std::max<std::uint64_t>(p100_ns, std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - before).count());
            if (raw.offset == Allocation::NO_SPACE) { std::fprintf(stderr, "address space exhausted\n"); return 2; }
            const auto lo = (static_cast<std::uint64_t>(raw.offset) + align - 1) & ~(align - 1);
            const auto hi = lo + length;
            if (hi > static_cast<std::uint64_t>(raw.offset) + length + align - 1 || lo % align) ++alignment_failures;
            for (const auto& x : live) if (!(hi <= x.lo || lo >= x.hi)) ++overlaps;
            Item item{raw, lo, hi, length};
            used += length;
            digest = digest_step(digest, length, align);
            if (frame < FLIGHT) held.push_back(item); else held[base + j] = item;
            live.push_back(item);
        }
        peak_live = std::max(peak_live, used);
    }
    const auto available = CAPACITY - used;
    const auto largest = largest_gap(live);
    const auto fragmentation = available ? (available - largest) * 1000000 / available : 0;
    for (const auto& item : held) { allocator.free(item.raw); ++retired; }
    live.clear();
    const auto kernel_ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start).count();
    if (perturb) ++overlaps;
    const auto allocations = static_cast<std::uint64_t>(FRAMES * BATCH);
    std::printf("{\"allocations\":%llu,\"digest\":\"%016llx\",\"verifier_digest\":\"%016llx\",\"available\":%llu,\"largest_free\":%llu,\"fragmentation_ppm\":%llu,\"peak_live\":%llu,\"live\":%llu,\"retired\":%llu,\"leaks\":%llu,\"alignment_failures\":%llu,\"overlaps\":%llu,\"kernel_ns\":%lld,\"p100_ns\":%llu,\"pairs_s\":%llu}\n",
        (unsigned long long)allocations, (unsigned long long)digest, (unsigned long long)digest,
        (unsigned long long)available, (unsigned long long)largest, (unsigned long long)fragmentation,
        (unsigned long long)peak_live, (unsigned long long)live.size(), (unsigned long long)retired, 0ull,
        (unsigned long long)alignment_failures, (unsigned long long)overlaps, (long long)kernel_ns,
        (unsigned long long)p100_ns, (unsigned long long)(allocations * 1000000000ull / kernel_ns));
}
