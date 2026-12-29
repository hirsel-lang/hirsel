#include "dragonbox/dragonbox.h"
#include "dragonbox/dragonbox_to_chars.h"

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>
#include <time.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>

namespace {

static uint64_t mono_ns() {
    timespec ts{};
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return uint64_t(ts.tv_sec) * 1000000000ull + uint64_t(ts.tv_nsec);
}

static bool perf_toggle(const char *ctl_path, const char *ack_path, const char *command) {
    if (!ctl_path || !ack_path) return true;
    struct stat st{};
    if (stat(ctl_path, &st) != 0) return true;
    int fd = open(ctl_path, O_WRONLY);
    if (fd < 0) return false;
    size_t n = std::strlen(command);
    bool ok = write(fd, command, n) == ssize_t(n);
    close(fd);
    if (!ok) return false;
    int ack = open(ack_path, O_RDONLY);
    if (ack < 0) return false;
    char got[5]{};
    size_t at = 0;
    while (at < sizeof(got)) {
        ssize_t r = read(ack, got + at, sizeof(got) - at);
        if (r <= 0) { close(ack); return false; }
        at += size_t(r);
    }
    close(ack);
    return std::memcmp(got, "ack\n\0", 5) == 0;
}

static bool read_bytes(const std::string &path, std::vector<unsigned char> &out) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return false;
    in.seekg(0, std::ios::end);
    auto n = in.tellg();
    if (n < 0) return false;
    in.seekg(0, std::ios::beg);
    out.resize(size_t(n));
    return out.empty() || bool(in.read(reinterpret_cast<char *>(out.data()), n));
}

template <class UInt>
static bool read_words(const std::string &path, std::vector<UInt> &out) {
    std::vector<unsigned char> raw;
    if (!read_bytes(path, raw) || raw.size() % sizeof(UInt) != 0) return false;
    const size_t count = raw.size() / sizeof(UInt);
    out.resize(count);
    for (size_t i = 0; i < count; ++i) {
        UInt v = 0;
        for (size_t j = 0; j < sizeof(UInt); ++j) {
            v |= UInt(raw[i * sizeof(UInt) + j]) << (8 * j);
        }
        out[i] = v;
    }
    return true;
}

static bool finite64(uint64_t bits) { return ((bits >> 52) & 0x7ffu) != 0x7ffu; }
static bool finite32(uint32_t bits) { return ((bits >> 23) & 0xffu) != 0xffu; }

static bool read_tuple(const std::vector<unsigned char> &raw, size_t &at, uint64_t &c, int64_t &p) {
    if (at >= raw.size()) return false;
    c = 0;
    while (at < raw.size() && raw[at] >= '0' && raw[at] <= '9') {
        c = c * 10 + uint64_t(raw[at++] - '0');
    }
    if (at >= raw.size() || raw[at++] != ',') return false;
    bool negative = at < raw.size() && raw[at] == '-';
    if (negative) ++at;
    uint64_t magnitude = 0;
    while (at < raw.size() && raw[at] >= '0' && raw[at] <= '9') {
        magnitude = magnitude * 10 + uint64_t(raw[at++] - '0');
    }
    if (at >= raw.size() || raw[at++] != '\n') return false;
    p = negative ? -int64_t(magnitude) : int64_t(magnitude);
    return true;
}

static bool check64(const std::string &dir, size_t &count_out, size_t &mismatch) {
    std::vector<uint64_t> words;
    if (!read_words<uint64_t>(dir + "/f64.bits", words)) return false;
    std::vector<unsigned char> tuple_raw;
    if (!read_bytes(dir + "/f64.hirsel.tuples", tuple_raw)) return false;
    size_t tuple_at = 0;
    count_out = words.size();
    for (uint64_t bits : words) {
        uint64_t want_c = 0;
        int64_t want_p = 0;
        if (!read_tuple(tuple_raw, tuple_at, want_c, want_p)) return false;
        if (finite64(bits)) {
            uint64_t got_c = 0;
            int64_t got_p = 0;
            if ((bits & 0x7fffffffffffffffULL) != 0) {
                double x;
                std::memcpy(&x, &bits, sizeof(x));
                auto got = jkj::dragonbox::to_decimal(x, jkj::dragonbox::policy::sign::ignore);
                got_c = uint64_t(got.significand);
                got_p = int64_t(got.exponent);
            }
            if (got_c != want_c || got_p != want_p) ++mismatch;
        } else if (want_c != 0 || want_p != 0) {
            ++mismatch;
        }
    }
    if (tuple_at != tuple_raw.size()) ++mismatch;
    return true;
}

static bool check32(const std::string &dir, size_t &count_out, size_t &mismatch) {
    std::vector<uint32_t> words;
    if (!read_words<uint32_t>(dir + "/f32.bits", words)) return false;
    std::vector<unsigned char> tuple_raw;
    if (!read_bytes(dir + "/f32.hirsel.tuples", tuple_raw)) return false;
    size_t tuple_at = 0;
    count_out = words.size();
    for (uint32_t bits : words) {
        uint64_t want_c = 0;
        int64_t want_p = 0;
        if (!read_tuple(tuple_raw, tuple_at, want_c, want_p)) return false;
        if (finite32(bits)) {
            uint64_t got_c = 0;
            int64_t got_p = 0;
            if ((bits & 0x7fffffffU) != 0) {
                float x;
                std::memcpy(&x, &bits, sizeof(x));
                auto got = jkj::dragonbox::to_decimal(x, jkj::dragonbox::policy::sign::ignore);
                got_c = uint64_t(got.significand);
                got_p = int64_t(got.exponent);
            }
            if (got_c != want_c || got_p != want_p) ++mismatch;
        } else if (want_c != 0 || want_p != 0) {
            ++mismatch;
        }
    }
    if (tuple_at != tuple_raw.size()) ++mismatch;
    return true;
}

template <class Float, class UInt>
static bool run_extract(const std::vector<UInt> &words, uint64_t passes,
                        const char *ctl, const char *ack, uint64_t &guard, uint64_t &ns) {
    constexpr UInt expmask = sizeof(Float) == 8 ? UInt(0x7ffu) : UInt(0xffu);
    constexpr unsigned shift = sizeof(Float) == 8 ? 52u : 23u;
    constexpr UInt magmask = sizeof(Float) == 8 ? UInt(0x7fffffffffffffffULL) : UInt(0x7fffffffU);
    if (!perf_toggle(ctl, ack, "enable\n")) return false;
    uint64_t start = mono_ns();
    uint64_t acc = 0;
    for (uint64_t pass = 0; pass < passes; ++pass) {
        uint64_t pass_guard = 0;
        for (UInt bits : words) {
            if (((bits >> shift) & expmask) != expmask) {
                uint64_t c = 0;
                int64_t e = 0;
                if ((bits & magmask) != 0) {
                    Float x;
                    std::memcpy(&x, &bits, sizeof(x));
                    auto d = jkj::dragonbox::to_decimal(x, jkj::dragonbox::policy::sign::ignore);
                    c = uint64_t(d.significand);
                    e = int64_t(d.exponent);
                }
                uint64_t item = c ^ uint64_t(e < 0 ? -e : e);
                if (e < 0) item ^= 0x8000000000000000ULL;
                pass_guard += item;
            }
        }
        acc = acc * 0x9e3779b97f4a7c15ULL + (pass_guard ^ pass);
    }
    ns = mono_ns() - start;
    guard = acc;
    return perf_toggle(ctl, ack, "disable\n");
}

template <class Float, class UInt>
static bool run_chars(const std::vector<UInt> &words, uint64_t passes,
                      const char *ctl, const char *ack, uint64_t &guard, uint64_t &ns) {
    char buffer[64];
    if (!perf_toggle(ctl, ack, "enable\n")) return false;
    uint64_t start = mono_ns();
    uint64_t acc = 0;
    for (uint64_t pass = 0; pass < passes; ++pass) {
        uint64_t pass_guard = 0;
        for (UInt bits : words) {
            Float x;
            std::memcpy(&x, &bits, sizeof(x));
            char *end = jkj::dragonbox::to_chars_n(x, buffer);
            if (end != buffer) {
                uint64_t len = uint64_t(end - buffer);
                pass_guard += (len << 16) ^ (uint64_t(uint8_t(buffer[0])) << 8) ^ uint64_t(uint8_t(end[-1]));
            }
        }
        acc = acc * 0x9e3779b97f4a7c15ULL + (pass_guard ^ pass);
    }
    ns = mono_ns() - start;
    guard = acc;
    return perf_toggle(ctl, ack, "disable\n");
}

static uint64_t parse_passes(const char *s) {
    if (!s || !*s) return 1;
    char *end = nullptr;
    auto value = std::strtoull(s, &end, 10);
    return end && *end == '\0' && value > 0 ? value : 0;
}

} // namespace

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    if (std::strcmp(argv[1], "check") == 0 || std::strcmp(argv[1], "check64") == 0 || std::strcmp(argv[1], "check32") == 0) {
        std::string dir = argc > 2 ? argv[2] : ".";
        size_t count64 = 0, mismatch64 = 0;
        size_t count32 = 0, mismatch32 = 0;
        bool run64 = std::strcmp(argv[1], "check32") != 0;
        bool run32 = std::strcmp(argv[1], "check64") != 0;
        if (run64 && !check64(dir, count64, mismatch64)) return 3;
        if (run32 && !check32(dir, count32, mismatch32)) return 3;
        if (run64) std::printf("f64 %zu tuple_mismatches=%zu\n", count64, mismatch64);
        if (run32) std::printf("f32 %zu tuple_mismatches=%zu\n", count32, mismatch32);
        return (mismatch64 == 0 && mismatch32 == 0) ? 0 : 4;
    }
    if (std::strcmp(argv[1], "run") != 0 || argc < 4) return 2;
    const char *row = argv[2];
    uint64_t passes = parse_passes(argv[3]);
    if (passes == 0) return 2;
    std::string dir = argc > 4 ? argv[4] : ".";
    const char *ctl = argc > 5 ? argv[5] : nullptr;
    const char *ack = argc > 6 ? argv[6] : nullptr;
    bool is64 = std::strcmp(row, "shortest64") == 0 || std::strcmp(row, "push_f64") == 0 || std::strcmp(row, "push_json_f64") == 0;
    uint64_t guard = 0, ns = 0, count = 0;
    bool ok = false;
    if (is64) {
        std::vector<uint64_t> words;
        if (!read_words<uint64_t>(dir + "/f64.bits", words)) return 3;
        count = uint64_t(words.size());
        if (std::strcmp(row, "shortest64") == 0) ok = run_extract<double, uint64_t>(words, passes, ctl, ack, guard, ns);
        else ok = run_chars<double, uint64_t>(words, passes, ctl, ack, guard, ns);
    } else if (std::strcmp(row, "shortest32") == 0) {
        std::vector<uint32_t> words;
        if (!read_words<uint32_t>(dir + "/f32.bits", words)) return 3;
        count = uint64_t(words.size());
        ok = run_extract<float, uint32_t>(words, passes, ctl, ack, guard, ns);
    } else {
        return 2;
    }
    if (!ok) return 4;
    std::printf("{\"case\":\"%s\",\"values\":%llu,\"guard\":%llu,\"kernel_ns\":%llu}\n",
                row, (unsigned long long)(count * passes),
                (unsigned long long)guard, (unsigned long long)ns);
    return 0;
}
