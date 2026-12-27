#include <algorithm>
#include <array>
#include <cassert>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fcntl.h>
#include <openssl/sha.h>
#include <unistd.h>
#include <string>
#include <vector>

using U = uint64_t;
constexpr U events = 10000000, seed = 4141;
struct Order {
    U price, qty, prev, next;
};
struct Level {
    U head, tail, depth;
};

struct Book {
    std::vector<Order> orders = std::vector<Order>(65537);
    std::array<Level, 128> levels{};
    U masks[2]{}, trades = 0, volume = 0;

    void add(U id, U p, U qty) {
        auto &l = levels[p];
        orders[id] = {p, qty, l.tail, 0};
        if (l.tail) orders[l.tail].next = id;
        else {
            l.head = id;
            masks[p / 64] |= U(1) << (p % 64);
        }
        l.tail = id;
        l.depth += qty;
    }

    void remove(U id) {
        auto &o = orders[id];
        auto &l = levels[o.price];
        if (o.prev) orders[o.prev].next = o.next;
        else l.head = o.next;
        if (o.next) orders[o.next].prev = o.prev;
        else l.tail = o.prev;
        l.depth -= o.qty;
        if (!l.depth) masks[o.price / 64] &= ~(U(1) << (o.price % 64));
        o.qty = 0;
    }

    void sweep(U side, U limit, U left) {
        while (left && masks[side]) {
            U tick = __builtin_ctzll(masks[side]);
            if (tick > limit) return;
            auto &l = levels[side * 64 + tick];
            auto &o = orders[l.head];
            U fill = std::min(o.qty, left);
            ++trades;
            volume += fill;
            left -= fill;
            if (fill == o.qty) remove(l.head);
            else {
                o.qty -= fill;
                l.depth -= fill;
            }
        }
    }

    void event(U x) {
        if (!(x & 7)) return sweep((x >> 3) & 1, (x >> 4) & 63, 1 + ((x >> 10) & 255));
        U id = 1 + ((x >> 16) & 65535), qty = 1 + ((x >> 32) & 127);
        U tick = std::min((x >> 40) & 63, (x >> 46) & 63);
        const auto old = orders[id];
        if (!old.qty) return add(id, ((x >> 52) & 64) + tick, qty);
        if (!(x & 8)) return remove(id);
        U p = x & 16 ? (old.price & 64) + tick : old.price;
        if (p == old.price && qty <= old.qty) {
            levels[p].depth -= old.qty - qty;
            orders[id].qty = qty;
        } else {
            remove(id);
            add(id, p, qty);
        }
    }

    std::string digest() const {
        std::vector<unsigned char> data;
        auto put = [&](U x) {
            for (int i = 0; i < 8; ++i) data.push_back(x >> (8 * i));
        };
        for (U p = 0; p < levels.size(); ++p) {
            put(p);
            put(levels[p].depth);
            for (U id = levels[p].head; id; id = orders[id].next) {
                put(id);
                put(orders[id].qty);
            }
            put(0);
        }
        unsigned char hash[SHA256_DIGEST_LENGTH];
        SHA256(data.data(), data.size(), hash);
        std::string text;
        char hex[3];
        for (auto v : hash) {
            snprintf(hex, sizeof hex, "%02x", v);
            text += hex;
        }
        return text;
    }
};

U now() {
    timespec t;
    int status = clock_gettime(CLOCK_MONOTONIC, &t);
    assert(status == 0);
    return U(t.tv_sec) * 1000000000 + t.tv_nsec;
}

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc != at + 2) return;
    int out = open(argv[at], O_WRONLY), in = open(argv[at + 1], O_RDONLY);
    ssize_t size = strlen(command);
    char got[5] = {};
    if (out < 0 || in < 0 || write(out, command, size) != size) abort();
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, 5 - n);
        if (more <= 0) abort();
        n += more;
    }
    if (memcmp(got, "ack\n", 5)) abort();
    close(out);
    close(in);
}

Book replay(std::vector<U> *samples) {
    Book book;
    U x = seed;
    for (U i = 0; i < events; ++i) {
        x = x * 6364136223846793005ULL + 1442695040888963407ULL;
        U word = x ^ (x >> 27);
        if (samples) {
            U before = now();
            book.event(word);
            samples->push_back(now() - before);
        } else book.event(word);
    }
    return book;
}

int main(int argc, char **argv) {
    std::string mode = argc > 1 ? argv[1] : "";
    if (mode == "check") {
        Book b = replay(nullptr);
        printf("%lu %lu %s\n", b.trades, b.volume, b.digest().c_str());
        return 0;
    }
    if (argc < 3 || (mode != "stream" && mode != "latency")) return 2;
    U passes = strtoull(argv[2], nullptr, 10);
    if (!passes) return 2;
    std::vector<U> samples;
    if (mode == "latency") samples.reserve(events * passes);
    Book last;
    perf_toggle(argc, argv, 3, "enable\n");
    U start = now();
    for (U i = 0; i < passes; ++i) last = replay(mode == "latency" ? &samples : nullptr);
    U ns = now() - start;
    perf_toggle(argc, argv, 3, "disable\n");
    printf("{\"events\":%lu,\"trades\":%lu,\"volume\":%lu,\"digest\":\"%s\",\"kernel_ns\":%lu",
           events * passes, last.trades, last.volume, last.digest().c_str(), ns);
    if (mode == "latency") {
        std::sort(samples.begin(), samples.end());
        U n = samples.size();
        printf(",\"p50_ns\":%lu,\"p99_ns\":%lu,\"p9999_ns\":%lu", samples[n / 2 - 1],
               samples[n / 100 * 99 - 1], samples[n / 10000 * 9999 - 1]);
    }
    puts("}");
}
