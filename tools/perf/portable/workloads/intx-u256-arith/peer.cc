#include <intx/intx.hpp>
#include <openssl/sha.h>
#include <chrono>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <stdexcept>
#include <string>
#include <vector>

using U = intx::uint256;
using W = intx::uint128;
using namespace std::chrono;
constexpr size_t n = 65536;

static U read(std::istream& f) {
    U x;
    for (size_t j = 0; j < 4; ++j)
        for (int k = 0; k < 8; ++k)
            x[j] |= uint64_t(uint8_t(f.get())) << (8 * k);
    if (!f) throw std::runtime_error("short corpus");
    return x;
}

template <unsigned N> static void add(std::string& log, const intx::uint<N>& x) {
    for (auto v : intx::as_words(x))
        for (int j = 0; j < 8; ++j)
            log += static_cast<char>(v >> (8 * j));
}

static uint8_t mul_div(U a, U b, U d, unsigned mode, U& result) {
    result = 0;
    if (!d) return 1;
    const auto product = intx::umul(a, b);
    if (static_cast<U>(product >> 256) >= d) return 2;
    const auto [q, r] = intx::udivrem(product, d);
    const auto base = static_cast<U>(q);
    bool up = mode == 1 && r != 0;
    if (mode >= 2) {
        const auto rest = d - r;
        up = r > rest || (r == rest && (mode == 3 || (base[0] & 1)));
    }
    if (up && base == ~U{}) return 2;
    result = up ? base + 1 : base;
    return 0;
}

static void special(std::string& log, U a, U d, const std::string& s) {
    const auto [q, r] = intx::udivrem(a, d);
    log += char(!d);
    add(log, q);
    add(log, r);
    const auto divisor = static_cast<W>(d);
    const auto [p, t] = intx::udivrem(static_cast<W>(a), divisor);
    log += char(!divisor);
    add(log, p);
    add(log, t);
    try {
        if (s.empty() || s.starts_with("0x") || s.starts_with("0X"))
            throw std::invalid_argument("decimal required");
        auto x = intx::from_string<U>(s);
        log += char(0);
        add(log, x);
    } catch (const std::out_of_range&) {
        log += char(2);
    } catch (const std::invalid_argument&) {
        log += char(3);
    }
    log += intx::to_string(a);
    log += '\n';
}

static void toggle(const char* ctl, const char* ack, const char* command) {
    if (!ctl || !std::filesystem::exists(ctl)) return;
    if (!(std::ofstream(ctl) << command)) throw std::runtime_error("perf command");
    char response[5];
    if (!std::ifstream(ack).read(response, 5) || std::memcmp(response, "ack\n", 5))
        throw std::runtime_error("perf acknowledgment");
}

int main(int argc, char** argv) {
    if (argc != 4 && argc != 6) return 2;
    const std::string op = argv[1];
    const unsigned rounds = std::stoul(argv[2]);
    const bool chain = op.ends_with("-chain");
    const auto kind = op.substr(0, op.rfind('-'));
    const auto path = std::filesystem::path(argv[3]);
    const bool short_text = kind.ends_with("short");
    const bool narrow = kind.starts_with("u128");
    const bool div = kind.starts_with("div");
    const bool parse = kind.starts_with("parse");
    const bool format = kind.starts_with("format");
    std::ifstream raw(path / "operands.bin"), numbers(path / "numbers.bin"), decimal(path / "decimal.txt");
    std::vector<U> a(n), b(n), d(n), y(n), r(n);
    std::vector<W> x(n), z(n), q(n), t(n);
    std::vector<uint8_t> status(n);
    std::vector<std::string> input(n), output(n);
    std::string log;
    for (size_t i = 0; i < n; ++i) {
        if (parse || kind == "special") {
            std::string small, full, other;
            if (!std::getline(decimal, small) || !std::getline(decimal, full) || !std::getline(decimal, other))
                throw std::runtime_error("decimal corpus");
            input[i] = short_text ? small : full;
            if (parse) continue;
            input[i] = other;
        }
        if (format) {
            const auto small = read(numbers), full = read(numbers);
            a[i] = short_text ? small : full;
            continue;
        }
        a[i] = read(raw);
        b[i] = read(raw);
        d[i] = read(raw);
        x[i] = static_cast<W>(a[i]);
        z[i] = static_cast<W>(b[i]);
        if (div) {
            const auto limbs = size_t(kind.back() - '0');
            if (limbs < 1 || limbs > 4) return 2;
            for (auto j = limbs; j < 4; ++j) d[i][j] = 0;
            if (!d[i][limbs - 1]) d[i][limbs - 1] = 1;
        }
        if (kind == "u128div") {
            if (!(i & 1)) z[i][1] = 0;
            if (!z[i][i & 1]) z[i][i & 1] = 1;
        }
        if (kind == "special") special(log, a[i], d[i], input[i]);
    }
    if (kind == "special") return std::fwrite(log.data(), 1, log.size(), stdout) != log.size();
    if (argc == 6) toggle(argv[4], argv[5], "enable\n");
    const auto start = steady_clock::now();
    for (unsigned k = 0; k < std::max(rounds, 1u); ++k) {
        uint64_t feed = 0;
        if (kind == "mul") {
            for (size_t i = 0; i < n; ++i) {
                auto v = a[i];
                if (chain) v[0] ^= feed;
                y[i] = v * b[i];
                if (chain) feed = y[i][3];
            }
        } else if (div) {
            for (size_t i = 0; i < n; ++i) {
                auto v = a[i];
                if (chain) v[0] ^= feed;
                std::tie(y[i], r[i]) = intx::udivrem(v, d[i]);
                if (chain) feed = r[i][0] ^ y[i][0];
            }
        } else if (kind == "muldiv") {
            for (size_t i = 0; i < n; ++i) {
                auto v = a[i];
                if (chain) v[0] ^= feed;
                status[i] = mul_div(v, b[i], d[i], i & 3, y[i]);
                if (chain) feed = y[i][0] ^ status[i];
            }
        } else if (kind == "u128mul") {
            for (size_t i = 0; i < n; ++i) {
                auto v = x[i];
                if (chain) v[0] ^= feed;
                q[i] = v * z[i];
                if (chain) feed = q[i][1];
            }
        } else if (kind == "u128div") {
            for (size_t i = 0; i < n; ++i) {
                auto v = x[i];
                if (chain) v[0] ^= feed;
                std::tie(q[i], t[i]) = intx::udivrem(v, z[i]);
                if (chain) feed = q[i][0] ^ t[i][0];
            }
        } else if (parse) {
            for (size_t i = 0; i < n; ++i) {
                y[i] = intx::from_string<U>(input[i ^ feed]);
                if (chain) feed = y[i][0] & 1;
            }
        } else if (format) {
            for (size_t i = 0; i < n; ++i) {
                auto v = a[i];
                if (chain) v[0] ^= feed;
                output[i] = intx::to_string(v);
                if (chain) feed = output[i].back() & 1;
            }
        } else return 2;
        asm volatile("" ::: "memory");
    }
    const auto ns = duration_cast<nanoseconds>(steady_clock::now() - start).count();
    if (argc == 6) toggle(argv[4], argv[5], "disable\n");
    for (size_t i = 0; i < n; ++i) {
        if (format) {
            log += output[i];
            log += '\n';
        } else if (narrow) {
            add(log, q[i]);
            if (kind == "u128div") add(log, t[i]);
        } else {
            if (kind == "muldiv") log += char(status[i]);
            add(log, y[i]);
            if (div) add(log, r[i]);
        }
    }
    if (!rounds) return std::fwrite(log.data(), 1, log.size(), stdout) != log.size();
    unsigned char hash[32];
    SHA256(reinterpret_cast<const unsigned char*>(log.data()), log.size(), hash);
    std::printf("{\"ops\":%zu,\"kernel_ns\":%lld,\"sha256\":\"", n * rounds, static_cast<long long>(ns));
    for (auto h : hash) std::printf("%02x", h);
    std::puts("\"}");
}
