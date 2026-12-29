// Faithful Sieve of Eratosthenes in C++20 matching Dave Plummer's Primes Drag Race
// (algorithm=base, faithful=yes, bits=1 and bits=8, single- and multi-threaded).
#include <chrono>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <string>
#include <thread>
#include <unistd.h>
#include <vector>

using SteadyClock = std::chrono::steady_clock;

static uint64_t isqrt_u64(uint64_t n) {
    if (n < 2) return n;
    uint64_t x = n;
    uint64_t y = (x + 1) >> 1;
    while (y < x) {
        x = y;
        y = (x + n / x) >> 1;
    }
    return x;
}

static int64_t expected_primes(uint64_t limit) {
    switch (limit) {
        case 10ULL: return 4;
        case 100ULL: return 25;
        case 1000ULL: return 168;
        case 10000ULL: return 1229;
        case 100000ULL: return 9592;
        case 1000000ULL: return 78498;
        case 10000000ULL: return 664579;
        case 100000000ULL: return 5761455;
        default: return -1;
    }
}

static uint64_t digest_mix(uint64_t primes, uint64_t prime_sum, uint64_t sample_acc) {
    uint64_t h = 0xcbf29ce484222325ULL;
    h = (h ^ primes) * 0x100000001b3ULL;
    h = (h ^ prime_sum) * 0x100000001b3ULL;
    h = (h ^ sample_acc) * 0x100000001b3ULL;
    return h;
}

class BitSieve {
    uint64_t limit_;
    uint64_t half_;
    std::vector<uint64_t> words_;

public:
    explicit BitSieve(uint64_t limit)
        : limit_(limit),
          half_((limit + 1) >> 1),
          words_((half_ + 63) >> 6, 0ULL) {}

    __attribute__((noinline))
    void run_sieve() {
        uint64_t half = half_;
        uint64_t qh = isqrt_u64(limit_) >> 1;
        uint64_t *words = words_.data();
        uint64_t factorh = 1;
        while (factorh <= qh) {
            uint64_t i = factorh;
            while (i <= qh) {
                if ((words[i >> 6] & (1ULL << (i & 63))) == 0) break;
                i++;
            }
            if (i > qh) break;
            uint64_t factor = (i << 1) + 1;
            factorh = i + 1;
            for (uint64_t idx = (factor * factor) >> 1; idx < half; idx += factor) {
                words[idx >> 6] |= (1ULL << (idx & 63));
            }
        }
    }

    inline bool is_prime_odd(uint64_t idx) const {
        return (words_[idx >> 6] & (1ULL << (idx & 63))) == 0;
    }

    uint64_t sample() const {
        if (half_ <= 1) return 0;
        uint64_t a = is_prime_odd(1) ? 1ULL : 0ULL;
        uint64_t b = is_prime_odd(half_ / 3) ? 2ULL : 0ULL;
        uint64_t c = is_prime_odd((half_ * 2) / 3) ? 4ULL : 0ULL;
        uint64_t d = is_prime_odd(half_ - 1) ? 8ULL : 0ULL;
        uint64_t e_idx = half_ > 9 ? half_ - 9 : 1;
        uint64_t e = is_prime_odd(e_idx) ? 16ULL : 0ULL;
        return a | b | c | d | e;
    }

    uint64_t count_primes() const {
        if (limit_ < 2) return 0;
        uint64_t count = 1;
        for (uint64_t i = 1; i < half_; i++) {
            if (is_prime_odd(i)) count++;
        }
        return count;
    }

    uint64_t sum_primes() const {
        if (limit_ < 2) return 0;
        uint64_t total = 2;
        for (uint64_t i = 1; i < half_; i++) {
            if (is_prime_odd(i)) total += (i << 1) + 1;
        }
        return total;
    }
};

class ByteSieve {
    uint64_t limit_;
    uint64_t half_;
    std::vector<uint8_t> flags_;

public:
    explicit ByteSieve(uint64_t limit)
        : limit_(limit),
          half_((limit + 1) >> 1),
          flags_(half_, 0) {}

    __attribute__((noinline))
    void run_sieve() {
        uint64_t half = half_;
        uint64_t qh = isqrt_u64(limit_) >> 1;
        uint8_t *flags = flags_.data();
        uint64_t factorh = 1;
        while (factorh <= qh) {
            uint64_t i = factorh;
            while (i <= qh) {
                if (flags[i] == 0) break;
                i++;
            }
            if (i > qh) break;
            uint64_t factor = (i << 1) + 1;
            factorh = i + 1;
            for (uint64_t idx = (factor * factor) >> 1; idx < half; idx += factor) {
                flags[idx] = 1;
            }
        }
    }

    inline bool is_prime_odd(uint64_t idx) const {
        return flags_[idx] == 0;
    }

    uint64_t sample() const {
        if (half_ <= 1) return 0;
        uint64_t a = is_prime_odd(1) ? 1ULL : 0ULL;
        uint64_t b = is_prime_odd(half_ / 3) ? 2ULL : 0ULL;
        uint64_t c = is_prime_odd((half_ * 2) / 3) ? 4ULL : 0ULL;
        uint64_t d = is_prime_odd(half_ - 1) ? 8ULL : 0ULL;
        uint64_t e_idx = half_ > 9 ? half_ - 9 : 1;
        uint64_t e = is_prime_odd(e_idx) ? 16ULL : 0ULL;
        return a | b | c | d | e;
    }

    uint64_t count_primes() const {
        if (limit_ < 2) return 0;
        uint64_t count = 1;
        for (uint64_t i = 1; i < half_; i++) {
            if (is_prime_odd(i)) count++;
        }
        return count;
    }

    uint64_t sum_primes() const {
        if (limit_ < 2) return 0;
        uint64_t total = 2;
        for (uint64_t i = 1; i < half_; i++) {
            if (is_prime_odd(i)) total += (i << 1) + 1;
        }
        return total;
    }
};

struct WorkerStats {
    uint64_t passes = 0;
    uint64_t sample_acc = 0;
};

static WorkerStats run_worker(uint64_t bits, uint64_t limit, SteadyClock::time_point deadline, uint64_t fixed_count) {
    WorkerStats st{};
    if (fixed_count > 0) {
        if (bits == 1) {
            for (uint64_t p = 0; p < fixed_count; p++) {
                BitSieve s(limit);
                s.run_sieve();
                st.sample_acc += s.sample();
            }
        } else {
            for (uint64_t p = 0; p < fixed_count; p++) {
                ByteSieve s(limit);
                s.run_sieve();
                st.sample_acc += s.sample();
            }
        }
        st.passes = fixed_count;
    } else {
        if (bits == 1) {
            while (SteadyClock::now() < deadline) {
                BitSieve s(limit);
                s.run_sieve();
                st.sample_acc += s.sample();
                st.passes++;
            }
        } else {
            while (SteadyClock::now() < deadline) {
                ByteSieve s(limit);
                s.run_sieve();
                st.sample_acc += s.sample();
                st.passes++;
            }
        }
    }
    return st;
}

static void verify_sieve(uint64_t bits, uint64_t limit, uint64_t &primes_out, uint64_t &sum_out) {
    if (bits == 1) {
        BitSieve s(limit);
        s.run_sieve();
        primes_out = s.count_primes();
        sum_out = s.sum_primes();
    } else {
        ByteSieve s(limit);
        s.run_sieve();
        primes_out = s.count_primes();
        sum_out = s.sum_primes();
    }
    int64_t exp = expected_primes(limit);
    if (exp >= 0 && primes_out != static_cast<uint64_t>(exp)) {
        std::fprintf(stderr, "prime count mismatch for limit %" PRIu64 ": got %" PRIu64 ", expected %" PRId64 "\n",
                     limit, primes_out, exp);
        std::exit(1);
    }
}

static void toggle_perf(const std::string &ctl_path, const std::string &ack_path, const char *command) {
    int out = open(ctl_path.c_str(), O_WRONLY);
    if (out < 0 || write(out, command, std::strlen(command)) != static_cast<ssize_t>(std::strlen(command))) {
        std::abort();
    }
    if (close(out) != 0) std::abort();
    int in = open(ack_path.c_str(), O_RDONLY);
    if (in < 0) std::abort();
    char got[5];
    size_t at = 0;
    while (at < sizeof(got)) {
        ssize_t n = read(in, got + at, sizeof(got) - at);
        if (n <= 0) std::abort();
        at += static_cast<size_t>(n);
    }
    if (close(in) != 0 || std::memcmp(got, "ack\n\0", sizeof(got)) != 0) std::abort();
}

static void execute_run(uint64_t bits, uint64_t threads, uint64_t seconds, uint64_t passes,
                        uint64_t limit, const std::string &label, bool as_json,
                        const std::string &perf_ctl, const std::string &perf_ack) {
    auto t0 = SteadyClock::now();
    auto deadline = t0 + std::chrono::seconds(seconds);
    uint64_t total_passes = 0;
    uint64_t total_acc = 0;
    if (!perf_ctl.empty()) toggle_perf(perf_ctl, perf_ack, "enable\n");

    if (threads <= 1) {
        auto st = run_worker(bits, limit, deadline, passes);
        total_passes = st.passes;
        total_acc = st.sample_acc;
    } else {
        std::vector<std::thread> pool;
        std::vector<WorkerStats> results(threads);
        pool.reserve(threads);
        uint64_t base = passes / threads;
        uint64_t rem = passes % threads;
        for (uint64_t i = 0; i < threads; i++) {
            uint64_t chunk = passes > 0 ? (base + (i < rem ? 1ULL : 0ULL)) : 0ULL;
            pool.emplace_back([&, i, chunk]() {
                results[i] = run_worker(bits, limit, deadline, chunk);
            });
        }
        for (uint64_t i = 0; i < threads; i++) {
            pool[i].join();
            total_passes += results[i].passes;
            total_acc += results[i].sample_acc;
        }
    }

    if (!perf_ctl.empty()) toggle_perf(perf_ctl, perf_ack, "disable\n");

    auto elapsed_ns = static_cast<uint64_t>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(SteadyClock::now() - t0).count());
    uint64_t primes = 0, prime_sum = 0;
    verify_sieve(bits, limit, primes, prime_sum);
    uint64_t dig = digest_mix(primes, prime_sum, total_acc);

    if (passes > 0 && as_json) {
        std::printf("{\"mode\":\"bits%" PRIu64 "\",\"bits\":%" PRIu64 ",\"threads\":%" PRIu64
                    ",\"limit\":%" PRIu64 ",\"passes\":%" PRIu64 ",\"primes\":%" PRIu64
                    ",\"prime_sum\":%" PRIu64 ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
                    bits, bits, threads, limit, total_passes, primes, prime_sum, dig, elapsed_ns);
    } else if (passes > 0) {
        std::printf("%s;%" PRIu64 ";%.6f;%" PRIu64 ";algorithm=base,faithful=yes,bits=%" PRIu64
                    " primes=%" PRIu64 " prime_sum=%" PRIu64 " digest=%016" PRIx64 "\n",
                    label.c_str(), total_passes, static_cast<double>(elapsed_ns) / 1e9, threads, bits,
                    primes, prime_sum, dig);
    } else {
        std::printf("%s;%" PRIu64 ";%.6f;%" PRIu64 ";algorithm=base,faithful=yes,bits=%" PRIu64 "\n",
                    label.c_str(), total_passes, static_cast<double>(elapsed_ns) / 1e9, threads, bits);
    }
}

int main(int argc, char **argv) {
    if (argc > 1 && std::strcmp(argv[1], "check") == 0) {
        for (uint64_t b : {1ULL, 8ULL}) {
            uint64_t primes = 0, prime_sum = 0;
            verify_sieve(b, 1000000ULL, primes, prime_sum);
            uint64_t acc = 0;
            if (b == 1) {
                BitSieve s(1000000ULL);
                s.run_sieve();
                acc = s.sample();
            } else {
                ByteSieve s(1000000ULL);
                s.run_sieve();
                acc = s.sample();
            }
            std::printf("bits%" PRIu64 " %" PRIu64 " %" PRIu64 " %016" PRIx64 "\n",
                        b, primes, prime_sum, digest_mix(primes, prime_sum, acc));
        }
        return 0;
    }

    uint64_t bits = 1;
    uint64_t threads = 1;
    uint64_t seconds = 5;
    uint64_t passes = 0;
    uint64_t limit = 1000000ULL;
    std::string label;
    bool run_all = false;
    bool as_json = false;
    std::string perf_ctl;
    std::string perf_ack;

    for (int i = 1; i < argc; i++) {
        if (std::strcmp(argv[i], "--bits") == 0 && i + 1 < argc) {
            bits = std::strtoull(argv[++i], nullptr, 10);
        } else if ((std::strcmp(argv[i], "--threads") == 0 || std::strcmp(argv[i], "-t") == 0) && i + 1 < argc) {
            threads = std::strtoull(argv[++i], nullptr, 10);
        } else if ((std::strcmp(argv[i], "--seconds") == 0 || std::strcmp(argv[i], "-s") == 0) && i + 1 < argc) {
            seconds = std::strtoull(argv[++i], nullptr, 10);
        } else if ((std::strcmp(argv[i], "--passes") == 0 || std::strcmp(argv[i], "-p") == 0) && i + 1 < argc) {
            passes = std::strtoull(argv[++i], nullptr, 10);
        } else if ((std::strcmp(argv[i], "--limit") == 0 || std::strcmp(argv[i], "-l") == 0) && i + 1 < argc) {
            limit = std::strtoull(argv[++i], nullptr, 10);
        } else if (std::strcmp(argv[i], "--label") == 0 && i + 1 < argc) {
            label = argv[++i];
        } else if (std::strcmp(argv[i], "--all") == 0) {
            run_all = true;
        } else if (std::strcmp(argv[i], "--json") == 0) {
            as_json = true;
        } else if (std::strcmp(argv[i], "--perf-fifo") == 0 && i + 2 < argc) {
            perf_ctl = argv[++i];
            perf_ack = argv[++i];
        } else {
            std::fprintf(stderr, "unknown argument: %s\n", argv[i]);
            return 2;
        }
    }

    if (run_all) {
        execute_run(1, 1, seconds, 0, limit, "cpp_bits1", false, "", "");
        execute_run(8, 1, seconds, 0, limit, "cpp_bits8", false, "", "");
        if (threads > 1) {
            execute_run(1, threads, seconds, 0, limit, "cpp_bits1_mt", false, "", "");
            execute_run(8, threads, seconds, 0, limit, "cpp_bits8_mt", false, "", "");
        }
        return 0;
    }

    if (label.empty()) {
        label = "cpp_bits" + std::to_string(bits) + (threads > 1 ? "_mt" : "");
    }
    execute_run(bits, threads, seconds, passes, limit, label, as_json, perf_ctl, perf_ack);
    return 0;
}
