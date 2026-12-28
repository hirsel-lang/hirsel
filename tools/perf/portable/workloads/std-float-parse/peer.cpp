#include "fast_float/fast_float.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <string>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <vector>

namespace {

struct Sha256 {
    uint32_t state[8];
    uint8_t buf[64];
    uint64_t total;
    size_t used;
};

static inline uint32_t rotr32(uint32_t x, int n) {
    return (x >> n) | (x << (32 - n));
}

static void sha256_init(Sha256 *ctx) {
    ctx->state[0] = 0x6a09e667u;
    ctx->state[1] = 0xbb67ae85u;
    ctx->state[2] = 0x3c6ef372u;
    ctx->state[3] = 0xa54ff53au;
    ctx->state[4] = 0x510e527fu;
    ctx->state[5] = 0x9b05688cu;
    ctx->state[6] = 0x1f83d9abu;
    ctx->state[7] = 0x5be0cd19u;
    ctx->total = 0;
    ctx->used = 0;
}

static void sha256_block(Sha256 *ctx, const uint8_t block[64]) {
    static const uint32_t k[64] = {
        0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u,
        0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
        0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u,
        0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
        0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
        0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
        0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u,
        0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
        0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u,
        0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
        0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u,
        0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
        0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u,
        0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
        0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
        0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
    };
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = (uint32_t(block[i * 4]) << 24) |
               (uint32_t(block[i * 4 + 1]) << 16) |
               (uint32_t(block[i * 4 + 2]) << 8) |
               uint32_t(block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->state[0], b = ctx->state[1], c = ctx->state[2], d = ctx->state[3];
    uint32_t e = ctx->state[4], f = ctx->state[5], g = ctx->state[6], h = ctx->state[7];
    for (int i = 0; i < 64; i++) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + s1 + ch + k[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = s0 + maj;
        h = g; g = f; f = e; e = d + temp1;
        d = c; c = b; b = a; a = temp1 + temp2;
    }
    ctx->state[0] += a; ctx->state[1] += b; ctx->state[2] += c; ctx->state[3] += d;
    ctx->state[4] += e; ctx->state[5] += f; ctx->state[6] += g; ctx->state[7] += h;
}

static void sha256_update(Sha256 *ctx, const uint8_t *data, size_t len) {
    ctx->total += len;
    while (len > 0) {
        size_t take = 64 - ctx->used;
        if (take > len) take = len;
        std::memcpy(ctx->buf + ctx->used, data, take);
        ctx->used += take;
        data += take;
        len -= take;
        if (ctx->used == 64) {
            sha256_block(ctx, ctx->buf);
            ctx->used = 0;
        }
    }
}

static std::string sha256_hex(const uint8_t *data, size_t len) {
    Sha256 ctx;
    sha256_init(&ctx);
    sha256_update(&ctx, data, len);
    uint64_t bits = ctx.total * 8u;
    uint8_t pad = 0x80u;
    sha256_update(&ctx, &pad, 1);
    uint8_t zero = 0;
    while (ctx.used != 56) sha256_update(&ctx, &zero, 1);
    uint8_t lenbuf[8];
    for (int i = 0; i < 8; i++) lenbuf[i] = uint8_t(bits >> (56 - i * 8));
    sha256_update(&ctx, lenbuf, 8);
    static const char digits[] = "0123456789abcdef";
    std::string hex(64, '0');
    for (int i = 0; i < 8; i++) {
        uint32_t v = ctx.state[i];
        for (int j = 0; j < 8; j++) {
            hex[size_t(i * 8 + j)] = digits[(v >> (28 - j * 4)) & 0xfu];
        }
    }
    return hex;
}

static uint64_t mono_ns() {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return uint64_t(ts.tv_sec) * 1000000000ull + uint64_t(ts.tv_nsec);
}

static bool perf_toggle(const char *ctl_path, const char *ack_path, const char *cmd) {
    if (!ctl_path || !ack_path) return true;
    struct stat st;
    if (stat(ctl_path, &st) != 0) return true;
    int fd = open(ctl_path, O_WRONLY);
    if (fd < 0) return false;
    size_t len = std::strlen(cmd);
    ssize_t w = write(fd, cmd, len);
    close(fd);
    if (w != ssize_t(len)) return false;
    int afd = open(ack_path, O_RDONLY);
    if (afd < 0) return false;
    char got[5];
    size_t pos = 0;
    while (pos < 5) {
        ssize_t r = read(afd, got + pos, 5 - pos);
        if (r <= 0) {
            close(afd);
            return false;
        }
        pos += size_t(r);
    }
    close(afd);
    return std::memcmp(got, "ack\n\0", 5) == 0;
}

static bool read_file_all(const std::string &path, std::vector<char> &out) {
    FILE *fp = std::fopen(path.c_str(), "rb");
    if (!fp) return false;
    if (std::fseek(fp, 0, SEEK_END) != 0) {
        std::fclose(fp);
        return false;
    }
    long sz = std::ftell(fp);
    if (sz < 0) {
        std::fclose(fp);
        return false;
    }
    std::rewind(fp);
    out.resize(size_t(sz));
    if (sz > 0 && std::fread(out.data(), 1, size_t(sz), fp) != size_t(sz)) {
        std::fclose(fp);
        return false;
    }
    std::fclose(fp);
    return true;
}

static bool write_file_all(const std::string &path, const void *data, size_t len) {
    FILE *fp = std::fopen(path.c_str(), "wb");
    if (!fp) return false;
    bool ok = (len == 0) || (std::fwrite(data, 1, len, fp) == len);
    std::fclose(fp);
    return ok;
}

static std::vector<uint64_t> index_lines(const std::vector<char> &buf) {
    std::vector<uint64_t> offsets;
    offsets.reserve(1000002);
    offsets.push_back(0);
    const char *p = buf.data();
    const size_t n = buf.size();
    for (size_t i = 0; i < n; i++) {
        if (p[i] == '\n') {
            offsets.push_back(uint64_t(i + 1));
        }
    }
    return offsets;
}

enum class ParseClass {
    Ok,
    OutOfRange,
    Invalid,
};

template <typename T>
static inline ParseClass parse_strict_decimal(const char *first, const char *last, T &val) {
    constexpr fast_float::parse_options opts{fast_float::chars_format::json};
    auto res = fast_float::from_chars_advanced(first, last, val, opts);
    if (res.ptr != last) {
        return ParseClass::Invalid;
    }
    if (res.ec == std::errc()) {
        return ParseClass::Ok;
    }
    if (res.ec == std::errc::result_out_of_range) {
        if (std::isinf(val)) {
            return ParseClass::OutOfRange;
        }
        return ParseClass::Ok;
    }
    return ParseClass::Invalid;
}

__attribute__((noinline))
static bool parse_all_f64(const char *data, const uint64_t *offsets, size_t count, uint64_t *out) {
    constexpr fast_float::parse_options opts{fast_float::chars_format::json};
    for (size_t i = 0; i < count; i++) {
        const char *first = data + offsets[i];
        const char *last = data + (offsets[i + 1] - 1);
        double v = 0.0;
        auto res = fast_float::from_chars_advanced(first, last, v, opts);
        if (__builtin_expect(
                res.ptr != last ||
                    (res.ec != std::errc() &&
                     !(res.ec == std::errc::result_out_of_range && !std::isinf(v))),
                0)) {
            return false;
        }
        uint64_t bits = 0;
        std::memcpy(&bits, &v, sizeof(bits));
        out[i] = bits;
    }
    return true;
}

__attribute__((noinline))
static bool parse_all_f32(const char *data, const uint64_t *offsets, size_t count, uint32_t *out) {
    constexpr fast_float::parse_options opts{fast_float::chars_format::json};
    for (size_t i = 0; i < count; i++) {
        const char *first = data + offsets[i];
        const char *last = data + (offsets[i + 1] - 1);
        float v = 0.0f;
        auto res = fast_float::from_chars_advanced(first, last, v, opts);
        if (__builtin_expect(
                res.ptr != last ||
                    (res.ec != std::errc() &&
                     !(res.ec == std::errc::result_out_of_range && !std::isinf(v))),
                0)) {
            return false;
        }
        uint32_t bits = 0;
        std::memcpy(&bits, &v, sizeof(bits));
        out[i] = bits;
    }
    return true;
}

static bool check_f64_case(const std::string &dir, const char *case_name, const char *file) {
    std::vector<char> buf;
    if (!read_file_all(dir + "/" + file, buf)) return false;
    auto offsets = index_lines(buf);
    size_t count = offsets.size() - 1;
    std::vector<uint64_t> bits(count, 0);
    if (!parse_all_f64(buf.data(), offsets.data(), count, bits.data())) return false;
    if (!write_file_all(std::string(case_name) + ".peer.bits", bits.data(), count * sizeof(uint64_t))) {
        return false;
    }
    std::string digest = sha256_hex(reinterpret_cast<const uint8_t *>(bits.data()), count * sizeof(uint64_t));
    std::printf("%s %zu %zu %s\n", case_name, count, buf.size(), digest.c_str());
    return true;
}

static bool check_f32_case(const std::string &dir, const char *case_name, const char *file) {
    std::vector<char> buf;
    if (!read_file_all(dir + "/" + file, buf)) return false;
    auto offsets = index_lines(buf);
    size_t count = offsets.size() - 1;
    std::vector<uint32_t> bits(count, 0);
    if (!parse_all_f32(buf.data(), offsets.data(), count, bits.data())) return false;
    if (!write_file_all(std::string(case_name) + ".peer.bits", bits.data(), count * sizeof(uint32_t))) {
        return false;
    }
    std::string digest = sha256_hex(reinterpret_cast<const uint8_t *>(bits.data()), count * sizeof(uint32_t));
    std::printf("%s %zu %zu %s\n", case_name, count, buf.size(), digest.c_str());
    return true;
}

static bool check_negative(const std::string &dir) {
    std::vector<char> buf;
    if (!read_file_all(dir + "/negative.txt", buf)) return false;
    auto offsets = index_lines(buf);
    size_t count = offsets.size() - 1;
    std::string report;
    report.reserve(count * 36);
    char tmp[32];
    for (size_t i = 0; i < count; i++) {
        const char *first = buf.data() + offsets[i];
        const char *last = buf.data() + (offsets[i + 1] - 1);
        double v64 = 0.0;
        switch (parse_strict_decimal(first, last, v64)) {
            case ParseClass::Ok: {
                uint64_t b64 = 0;
                std::memcpy(&b64, &v64, sizeof(b64));
                std::snprintf(tmp, sizeof(tmp), "OK:%016llx", static_cast<unsigned long long>(b64));
                report.append(tmp);
                break;
            }
            case ParseClass::OutOfRange:
                report.append("OOR");
                break;
            case ParseClass::Invalid:
                report.append("INV");
                break;
        }
        report.push_back(' ');
        float v32 = 0.0f;
        switch (parse_strict_decimal(first, last, v32)) {
            case ParseClass::Ok: {
                uint32_t b32 = 0;
                std::memcpy(&b32, &v32, sizeof(b32));
                std::snprintf(tmp, sizeof(tmp), "OK:%08x", b32);
                report.append(tmp);
                break;
            }
            case ParseClass::OutOfRange:
                report.append("OOR");
                break;
            case ParseClass::Invalid:
                report.append("INV");
                break;
        }
        report.push_back('\n');
    }
    if (!write_file_all("negative.peer.out", report.data(), report.size())) return false;
    std::string digest = sha256_hex(reinterpret_cast<const uint8_t *>(report.data()), report.size());
    std::printf("negative %zu %zu %s\n", count, buf.size(), digest.c_str());
    return true;
}

static bool case_file_and_width(const std::string &name, std::string &file, bool &is_f64) {
    if (name == "parse64-short") {
        file = "short.txt";
        is_f64 = true;
        return true;
    }
    if (name == "parse64-full64") {
        file = "full64.txt";
        is_f64 = true;
        return true;
    }
    if (name == "parse64-extreme") {
        file = "extreme.txt";
        is_f64 = true;
        return true;
    }
    if (name == "parse32-short") {
        file = "short.txt";
        is_f64 = false;
        return true;
    }
    if (name == "parse32-mixed32") {
        file = "mixed32.txt";
        is_f64 = false;
        return true;
    }
    return false;
}

} // namespace

int main(int argc, char **argv) {
    if (argc < 3) {
        std::fprintf(stderr, "usage: peer check <dir> | peer run <case> <passes> <dir> [perf.ctl perf.ack]\n");
        return 2;
    }
    std::string mode = argv[1];
    if (mode == "check") {
        std::string dir = argv[2];
        if (!check_f64_case(dir, "parse64-short", "short.txt")) return 1;
        if (!check_f64_case(dir, "parse64-full64", "full64.txt")) return 1;
        if (!check_f64_case(dir, "parse64-extreme", "extreme.txt")) return 1;
        if (!check_f32_case(dir, "parse32-short", "short.txt")) return 1;
        if (!check_f32_case(dir, "parse32-mixed32", "mixed32.txt")) return 1;
        if (!check_negative(dir)) return 1;
        return 0;
    }
    if (mode != "run" || argc < 5) {
        std::fprintf(stderr, "expected check or run\n");
        return 2;
    }
    std::string case_name = argv[2];
    uint64_t passes = std::strtoull(argv[3], nullptr, 10);
    if (passes == 0) {
        std::fprintf(stderr, "passes must be >= 1\n");
        return 2;
    }
    std::string dir = argv[4];
    const char *ctl = argc >= 7 ? argv[5] : nullptr;
    const char *ack = argc >= 7 ? argv[6] : nullptr;

    std::string file;
    bool is_f64 = true;
    if (!case_file_and_width(case_name, file, is_f64)) {
        std::fprintf(stderr, "unknown case %s\n", case_name.c_str());
        return 2;
    }

    std::vector<char> buf;
    if (!read_file_all(dir + "/" + file, buf)) {
        std::fprintf(stderr, "cannot read %s/%s\n", dir.c_str(), file.c_str());
        return 1;
    }
    auto offsets = index_lines(buf);
    size_t count = offsets.size() - 1;
    uint64_t tokens = uint64_t(count) * passes;
    uint64_t in_bytes = uint64_t(buf.size()) * passes;

    if (is_f64) {
        std::vector<uint64_t> bits(count, 0);
        uint64_t guard = 0;
        if (!perf_toggle(ctl, ack, "enable\n")) return 1;
        uint64_t start = mono_ns();
        for (uint64_t p = 0; p < passes; p++) {
            if (!parse_all_f64(buf.data(), offsets.data(), count, bits.data())) return 1;
            asm volatile("" : : "r"(bits.data()) : "memory");
            guard ^= bits[size_t(p % count)];
        }
        uint64_t ns = mono_ns() - start;
        if (!perf_toggle(ctl, ack, "disable\n")) return 1;
        std::string digest = sha256_hex(reinterpret_cast<const uint8_t *>(bits.data()), count * sizeof(uint64_t));
        std::printf(
            "{\"case\":\"%s\",\"tokens\":%llu,\"in_bytes\":%llu,\"digest\":\"%s\",\"guard\":%llu,\"kernel_ns\":%llu}\n",
            case_name.c_str(),
            static_cast<unsigned long long>(tokens),
            static_cast<unsigned long long>(in_bytes),
            digest.c_str(),
            static_cast<unsigned long long>(guard),
            static_cast<unsigned long long>(ns));
    } else {
        std::vector<uint32_t> bits(count, 0);
        uint64_t guard = 0;
        if (!perf_toggle(ctl, ack, "enable\n")) return 1;
        uint64_t start = mono_ns();
        for (uint64_t p = 0; p < passes; p++) {
            if (!parse_all_f32(buf.data(), offsets.data(), count, bits.data())) return 1;
            asm volatile("" : : "r"(bits.data()) : "memory");
            guard ^= uint64_t(bits[size_t(p % count)]);
        }
        uint64_t ns = mono_ns() - start;
        if (!perf_toggle(ctl, ack, "disable\n")) return 1;
        std::string digest = sha256_hex(reinterpret_cast<const uint8_t *>(bits.data()), count * sizeof(uint32_t));
        std::printf(
            "{\"case\":\"%s\",\"tokens\":%llu,\"in_bytes\":%llu,\"digest\":\"%s\",\"guard\":%llu,\"kernel_ns\":%llu}\n",
            case_name.c_str(),
            static_cast<unsigned long long>(tokens),
            static_cast<unsigned long long>(in_bytes),
            digest.c_str(),
            static_cast<unsigned long long>(guard),
            static_cast<unsigned long long>(ns));
    }
    return 0;
}
