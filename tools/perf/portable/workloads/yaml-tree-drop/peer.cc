#include <algorithm>
#include <array>
#include <charconv>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <unistd.h>
#include <unordered_set>
#include <vector>

#include <ryml.hpp>
#include <ryml_std.hpp>

namespace {

struct ParseError : std::runtime_error {
    using std::runtime_error::runtime_error;
};

static void ryml_err_basic(c4::csubstr msg, const ryml::ErrorDataBasic &, void *) {
    throw ParseError(std::string(msg.str ? msg.str : "", msg.len));
}
static void ryml_err_parse(c4::csubstr msg, const ryml::ErrorDataParse &, void *) {
    throw ParseError(std::string(msg.str ? msg.str : "", msg.len));
}
static void ryml_err_visit(c4::csubstr msg, const ryml::ErrorDataVisit &, void *) {
    throw ParseError(std::string(msg.str ? msg.str : "", msg.len));
}

static ryml::Callbacks make_ryml_callbacks() {
    ryml::Callbacks cb = ryml::get_callbacks();
    cb.set_error_basic(ryml_err_basic);
    cb.set_error_parse(ryml_err_parse);
    cb.set_error_visit(ryml_err_visit);
    return cb;
}

struct Sha256 {
    uint32_t h[8];
    uint8_t buf[64];
    size_t len = 0;
    uint64_t total = 0;

    Sha256() { reset(); }

    void reset() {
        h[0] = 0x6a09e667u; h[1] = 0xbb67ae85u; h[2] = 0x3c6ef372u; h[3] = 0xa54ff53au;
        h[4] = 0x510e527fu; h[5] = 0x9b05688cu; h[6] = 0x1f83d9abu; h[7] = 0x5be0cd19u;
        len = 0;
        total = 0;
    }

    static inline uint32_t rotr(uint32_t x, uint32_t n) { return (x >> n) | (x << (32u - n)); }

    void compress(const uint8_t block[64]) {
        static const uint32_t k[64] = {
            0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,
            0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,
            0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,
            0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,
            0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,
            0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,
            0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,
            0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffa,0xa4506cebu,0xbef9a3f7u,0xc67178f2u
        };
        uint32_t w[64];
        for (int i = 0; i < 16; ++i) {
            w[i] = (uint32_t(block[4 * i]) << 24) | (uint32_t(block[4 * i + 1]) << 16) |
                   (uint32_t(block[4 * i + 2]) << 8) | uint32_t(block[4 * i + 3]);
        }
        for (int i = 16; i < 64; ++i) {
            uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
            uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
        for (int i = 0; i < 64; ++i) {
            uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
            uint32_t ch = (e & f) ^ ((~e) & g);
            uint32_t t1 = hh + S1 + ch + k[i] + w[i];
            uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
            uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            uint32_t t2 = S0 + maj;
            hh = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d;
        h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    }

    void update(const void *data, size_t n) {
        const uint8_t *p = static_cast<const uint8_t *>(data);
        total += n;
        while (n > 0) {
            size_t take = std::min(n, 64 - len);
            std::memcpy(buf + len, p, take);
            len += take;
            p += take;
            n -= take;
            if (len == 64) {
                compress(buf);
                len = 0;
            }
        }
    }

    void update_u8(uint8_t v) { update(&v, 1); }
    void update_u64_le(uint64_t v) {
        uint8_t b[8];
        for (int i = 0; i < 8; ++i) b[i] = uint8_t((v >> (8 * i)) & 0xffu);
        update(b, 8);
    }

    std::string hex() {
        uint64_t bits = total * 8;
        uint8_t pad = 0x80;
        update(&pad, 1);
        uint8_t zero = 0;
        while (len != 56) update(&zero, 1);
        uint8_t be[8];
        for (int i = 0; i < 8; ++i) be[i] = uint8_t((bits >> (56 - 8 * i)) & 0xffu);
        update(be, 8);
        static const char hexch[] = "0123456789abcdef";
        std::string out(64, '0');
        for (int i = 0; i < 8; ++i) {
            for (int j = 0; j < 8; ++j) {
                out[i * 8 + j] = hexch[(h[i] >> (28 - 4 * j)) & 0xfu];
            }
        }
        return out;
    }
};

struct PerfFifo {
    std::string ctl;
    std::string ack;
    bool enabled = false;

    void init(const std::string &c, const std::string &a) {
        if (!c.empty() && !a.empty() && ::access(c.c_str(), F_OK) == 0 && ::access(a.c_str(), F_OK) == 0) {
            ctl = c;
            ack = a;
            enabled = true;
        }
    }

    void send(const char *cmd) const {
        if (!enabled) return;
        int fd = ::open(ctl.c_str(), O_WRONLY);
        if (fd < 0) throw std::runtime_error("cannot open perf.ctl");
        size_t n = std::strlen(cmd);
        ssize_t w = ::write(fd, cmd, n);
        ::close(fd);
        if (w != ssize_t(n)) throw std::runtime_error("cannot write perf.ctl");
        int afd = ::open(ack.c_str(), O_RDONLY);
        if (afd < 0) throw std::runtime_error("cannot open perf.ack");
        char buf[16];
        size_t got = 0;
        while (got < 5) {
            ssize_t r = ::read(afd, buf + got, 5 - got);
            if (r <= 0) {
                ::close(afd);
                throw std::runtime_error("perf.ack closed");
            }
            got += size_t(r);
        }
        ::close(afd);
        if (std::memcmp(buf, "ack\n\0", 5) != 0) throw std::runtime_error("perf did not ack");
    }
};

static uint64_t mono_ns() {
    using namespace std::chrono;
    return uint64_t(duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count());
}

struct EditOp {
    uint8_t op = 0;
    uint16_t tpl_id = 0;
    uint32_t child_idx = 0;
    uint32_t seed = 0;
    std::vector<uint32_t> path;
};

struct PackDoc {
    uint32_t id = 0;
    uint32_t tier_depth = 0;
    std::string yaml;
    std::vector<EditOp> edits;
};

struct RefuseCase {
    std::string name;
    std::string yaml;
};

static uint32_t read_u32(const std::vector<uint8_t> &buf, size_t &at) {
    if (at + 4 > buf.size()) throw std::runtime_error("truncated pack");
    uint32_t v = uint32_t(buf[at]) | (uint32_t(buf[at + 1]) << 8) |
                 (uint32_t(buf[at + 2]) << 16) | (uint32_t(buf[at + 3]) << 24);
    at += 4;
    return v;
}

static uint16_t read_u16(const std::vector<uint8_t> &buf, size_t &at) {
    if (at + 2 > buf.size()) throw std::runtime_error("truncated pack");
    uint16_t v = uint16_t(buf[at]) | (uint16_t(buf[at + 1]) << 8);
    at += 2;
    return v;
}

static std::vector<uint8_t> read_file_bytes(const std::string &path) {
    std::ifstream ifs(path, std::ios::binary);
    if (!ifs) throw std::runtime_error("cannot open " + path);
    ifs.seekg(0, std::ios::end);
    std::streamoff sz = ifs.tellg();
    ifs.seekg(0, std::ios::beg);
    std::vector<uint8_t> buf(size_t(sz > 0 ? sz : 0));
    if (sz > 0) ifs.read(reinterpret_cast<char *>(buf.data()), sz);
    return buf;
}

static std::vector<PackDoc> load_pack(const std::string &path) {
    std::vector<uint8_t> buf = read_file_bytes(path);
    if (buf.size() < 8 || std::memcmp(buf.data(), "YTD1", 4) != 0) {
        throw std::runtime_error("bad pack magic");
    }
    size_t at = 4;
    uint32_t n = read_u32(buf, at);
    std::vector<PackDoc> docs;
    docs.reserve(n);
    for (uint32_t i = 0; i < n; ++i) {
        PackDoc d;
        d.id = read_u32(buf, at);
        d.tier_depth = read_u32(buf, at);
        uint32_t ylen = read_u32(buf, at);
        uint32_t elen = read_u32(buf, at);
        if (at + ylen > buf.size()) throw std::runtime_error("truncated yaml");
        d.yaml.assign(reinterpret_cast<const char *>(buf.data() + at), ylen);
        at += ylen;
        d.edits.reserve(elen);
        for (uint32_t j = 0; j < elen; ++j) {
            if (at + 2 > buf.size()) throw std::runtime_error("truncated edit");
            EditOp e;
            e.op = buf[at++];
            uint8_t plen = buf[at++];
            e.tpl_id = read_u16(buf, at);
            e.child_idx = read_u32(buf, at);
            e.seed = read_u32(buf, at);
            e.path.reserve(plen);
            for (uint8_t k = 0; k < plen; ++k) e.path.push_back(read_u32(buf, at));
            d.edits.push_back(std::move(e));
        }
        docs.push_back(std::move(d));
    }
    if (at != buf.size()) throw std::runtime_error("trailing bytes in pack");
    return docs;
}

static std::vector<RefuseCase> load_refuse_pack(const std::string &path) {
    std::vector<uint8_t> buf = read_file_bytes(path);
    if (buf.size() < 8 || std::memcmp(buf.data(), "YTR1", 4) != 0) {
        throw std::runtime_error("bad refuse pack magic");
    }
    size_t at = 4;
    uint32_t n = read_u32(buf, at);
    std::vector<RefuseCase> out;
    out.reserve(n);
    for (uint32_t i = 0; i < n; ++i) {
        uint32_t nlen = read_u32(buf, at);
        uint32_t ylen = read_u32(buf, at);
        if (at + nlen + ylen > buf.size()) throw std::runtime_error("truncated refuse case");
        RefuseCase c;
        c.name.assign(reinterpret_cast<const char *>(buf.data() + at), nlen);
        at += nlen;
        c.yaml.assign(reinterpret_cast<const char *>(buf.data() + at), ylen);
        at += ylen;
        out.push_back(std::move(c));
    }
    return out;
}

// ============================================================================
// Core Schema scalar typing (YAML 1.2.2)
// ============================================================================

enum class ScalarKind : uint8_t {
    Null,
    Bool,
    Int,
    Float,
    Text
};

struct RymlScalar {
    ScalarKind kind = ScalarKind::Null;
    uint8_t flags = 0; // bit 0: bool value; bit 1: text stored in extra_arena (else tree key/val)
    uint32_t off = 0;
    uint32_t len = 0;
    uint64_t fbits = 0;
};
static_assert(std::is_trivially_destructible<RymlScalar>::value, "RymlScalar must be trivially destructible");

struct TypedScalar {
    ScalarKind kind = ScalarKind::Null;
    bool bval = false;
    uint64_t fbits = 0;
    std::string_view view;
    std::string owned;

    std::string_view text() const noexcept {
        return owned.empty() ? view : std::string_view(owned);
    }
};

static inline int ascii_digit(char c, int radix) noexcept {
    int d = -1;
    if (c >= '0' && c <= '9') d = c - '0';
    else if (c >= 'a' && c <= 'f') d = 10 + (c - 'a');
    else if (c >= 'A' && c <= 'F') d = 10 + (c - 'A');
    return (d >= 0 && d < radix) ? d : -1;
}

static int integer_base(std::string_view s) noexcept {
    if (s.empty()) return 0;
    size_t at = (s[0] == '-' || s[0] == '+') ? 1 : 0;
    int radix = 10;
    if (at == 0 && s.size() >= 2 && s[0] == '0') {
        if (s[1] == 'o') { radix = 8; at = 2; }
        else if (s[1] == 'x') { radix = 16; at = 2; }
    }
    if (at >= s.size()) return 0;
    for (size_t i = at; i < s.size(); ++i) {
        if (ascii_digit(s[i], radix) < 0) return 0;
    }
    return radix;
}

static std::string canonical_integer(std::string_view s, int radix) {
    size_t at = (radix == 10) ? ((s[0] == '-' || s[0] == '+') ? 1 : 0) : 2;
    while (at < s.size() && s[at] == '0') ++at;
    if (at == s.size()) return "0";
    if (radix == 10) {
        std::string res;
        if (s[0] == '-') res.push_back('-');
        res.append(s.data() + at, s.size() - at);
        return res;
    }
    std::vector<uint64_t> limbs;
    const uint64_t base = uint64_t(radix);
    for (; at < s.size(); ++at) {
        uint64_t carry = uint64_t(ascii_digit(s[at], radix));
        for (size_t i = 0; i < limbs.size(); ++i) {
            uint64_t n = limbs[i] * base + carry;
            limbs[i] = n % 1000000000ULL;
            carry = n / 1000000000ULL;
        }
        if (carry != 0) limbs.push_back(carry);
    }
    std::string res = std::to_string(limbs.back());
    char buf[16];
    for (size_t i = limbs.size() - 1; i-- > 0;) {
        std::snprintf(buf, sizeof(buf), "%09llu", static_cast<unsigned long long>(limbs[i]));
        res.append(buf, 9);
    }
    return res;
}

static bool parse_yaml_float(std::string_view s, uint64_t &out_bits) noexcept {
    if (s.empty()) return false;
    size_t width = (s[0] == '-' || s[0] == '+') ? 1 : 0;
    uint64_t sign = (s[0] == '-') ? 0x8000000000000000ULL : 0ULL;
    std::string_view u = s.substr(width);
    if (u == ".inf" || u == ".Inf" || u == ".INF") {
        out_bits = sign | 0x7ff0000000000000ULL;
        return true;
    }
    if (width == 0 && (s == ".nan" || s == ".NaN" || s == ".NAN")) {
        out_bits = 0x7ff8000000000000ULL;
        return true;
    }
    size_t whole_end = width;
    while (whole_end < s.size() && s[whole_end] >= '0' && s[whole_end] <= '9') ++whole_end;
    bool point = (whole_end < s.size() && s[whole_end] == '.');
    size_t frac_start = point ? (whole_end + 1) : whole_end;
    size_t frac_end = frac_start;
    while (frac_end < s.size() && s[frac_end] >= '0' && s[frac_end] <= '9') ++frac_end;
    if (whole_end == width && frac_end == frac_start) return false;
    size_t at = frac_end;
    if (at < s.size() && (s[at] == 'e' || s[at] == 'E')) {
        ++at;
        if (at < s.size() && (s[at] == '+' || s[at] == '-')) ++at;
        size_t first = at;
        while (at < s.size() && s[at] >= '0' && s[at] <= '9') ++at;
        if (at == first) return false;
    }
    if (at != s.size()) return false;

    const char *p = s.data();
    const char *end = s.data() + s.size();
    if (s[0] == '+') ++p;
    double val = 0.0;
    auto r = std::from_chars(p, end, val);
    if (r.ec == std::errc::result_out_of_range) {
        if (val == 0.0) {
            out_bits = sign;
        } else {
            out_bits = sign | 0x7ff0000000000000ULL;
        }
        return true;
    }
    if (r.ec != std::errc() || r.ptr != end) return false;
    uint64_t bits = 0;
    std::memcpy(&bits, &val, sizeof(bits));
    if (val == 0.0) bits = sign;
    out_bits = bits;
    return true;
}

static inline bool may_be_typed(char c) noexcept {
    switch (c) {
        case '~': case 'n': case 'N': case 't': case 'T':
        case 'f': case 'F': case '+': case '-': case '.':
            return true;
        default:
            return c >= '0' && c <= '9';
    }
}

static TypedScalar resolve_scalar(c4::csubstr raw, bool is_plain, bool is_nil) {
    TypedScalar out;
    if (is_nil && is_plain) {
        out.kind = ScalarKind::Null;
        return out;
    }
    std::string_view sv(raw.str ? raw.str : "", raw.len);
    if (!is_plain) {
        out.kind = ScalarKind::Text;
        out.view = sv;
        return out;
    }
    if (sv.empty()) {
        out.kind = ScalarKind::Null;
        return out;
    }
    if (!may_be_typed(sv[0])) {
        out.kind = ScalarKind::Text;
        out.view = sv;
        return out;
    }
    if (sv == "~" || sv == "null" || sv == "Null" || sv == "NULL") {
        out.kind = ScalarKind::Null;
        return out;
    }
    if (sv == "true" || sv == "True" || sv == "TRUE") {
        out.kind = ScalarKind::Bool;
        out.bval = true;
        return out;
    }
    if (sv == "false" || sv == "False" || sv == "FALSE") {
        out.kind = ScalarKind::Bool;
        out.bval = false;
        return out;
    }
    int radix = integer_base(sv);
    if (radix != 0) {
        out.kind = ScalarKind::Int;
        size_t sw = (sv[0] == '-' || sv[0] == '+') ? 1 : 0;
        if (radix == 10 && sv[0] != '+' && (sv[sw] != '0' || (sw == 0 && sv.size() == 1))) {
            out.view = sv;
        } else {
            out.owned = canonical_integer(sv, radix);
        }
        return out;
    }
    uint64_t fbits = 0;
    if (parse_yaml_float(sv, fbits)) {
        out.kind = ScalarKind::Float;
        out.fbits = fbits;
        return out;
    }
    out.kind = ScalarKind::Text;
    out.view = sv;
    return out;
}

static inline bool same_typed_scalar(const TypedScalar &a, const TypedScalar &b) noexcept {
    if (a.kind != b.kind) return false;
    switch (a.kind) {
        case ScalarKind::Null: return true;
        case ScalarKind::Bool: return a.bval == b.bval;
        case ScalarKind::Float: return a.fbits == b.fbits;
        case ScalarKind::Int:
        case ScalarKind::Text: return a.text() == b.text();
    }
    return false;
}

struct TypedKeyRef {
    ScalarKind kind;
    uint64_t val; // bool/fbits or hash
    std::string_view sv;

    bool operator==(const TypedKeyRef &o) const noexcept {
        if (kind != o.kind) return false;
        if (kind == ScalarKind::Int || kind == ScalarKind::Text) return sv == o.sv;
        return val == o.val;
    }
};

struct TypedKeyHash {
    size_t operator()(const TypedKeyRef &k) const noexcept {
        uint64_t h = uint64_t(k.kind) * 0x9e3779b97f4a7c15ULL;
        if (k.kind == ScalarKind::Int || k.kind == ScalarKind::Text) {
            h ^= std::hash<std::string_view>{}(k.sv) + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2);
        } else {
            h ^= k.val * 0xbf58476d1ce4e5b9ULL;
        }
        return size_t(h);
    }
};

static inline TypedKeyRef make_key_ref(const TypedScalar &s) noexcept {
    switch (s.kind) {
        case ScalarKind::Null: return {s.kind, 0, {}};
        case ScalarKind::Bool: return {s.kind, s.bval ? 1ULL : 0ULL, {}};
        case ScalarKind::Float: return {s.kind, s.fbits, {}};
        case ScalarKind::Int:
        case ScalarKind::Text: return {s.kind, 0, s.text()};
    }
    return {ScalarKind::Null, 0, {}};
}

// ============================================================================
// Owned C++ tree (same ownership model as Hirsel's yaml.Value)
// ============================================================================

struct OwnedEntry;

struct OwnedNode {
    enum class Tag : uint8_t { Null, Bool, Int, Float, Text, Seq, Map };
    Tag tag = Tag::Null;
    union {
        bool b;
        uint64_t fbits;
        std::string str;
        std::vector<OwnedNode> seq;
        std::vector<OwnedEntry> map;
    };

    OwnedNode() noexcept : tag(Tag::Null), b(false) {}

    static OwnedNode make_null() noexcept { return OwnedNode(); }
    static OwnedNode make_bool(bool v) noexcept {
        OwnedNode n; n.tag = Tag::Bool; n.b = v; return n;
    }
    static OwnedNode make_float(uint64_t bits) noexcept {
        OwnedNode n; n.tag = Tag::Float; n.fbits = bits; return n;
    }
    static OwnedNode make_int(std::string s) noexcept {
        OwnedNode n; n.tag = Tag::Int; new (&n.str) std::string(std::move(s)); return n;
    }
    static OwnedNode make_int_view(std::string_view sv) {
        OwnedNode n; n.tag = Tag::Int; new (&n.str) std::string(sv); return n;
    }
    static OwnedNode make_text(std::string s) noexcept {
        OwnedNode n; n.tag = Tag::Text; new (&n.str) std::string(std::move(s)); return n;
    }
    static OwnedNode make_text_view(std::string_view sv) {
        OwnedNode n; n.tag = Tag::Text; new (&n.str) std::string(sv); return n;
    }
    static OwnedNode make_seq(std::vector<OwnedNode> v) noexcept {
        OwnedNode n; n.tag = Tag::Seq; new (&n.seq) std::vector<OwnedNode>(std::move(v)); return n;
    }
    static OwnedNode make_map(std::vector<OwnedEntry> v) noexcept {
        OwnedNode n; n.tag = Tag::Map; new (&n.map) std::vector<OwnedEntry>(std::move(v)); return n;
    }

    ~OwnedNode() noexcept { destroy(); }

    OwnedNode(OwnedNode &&o) noexcept : tag(o.tag) {
        move_from(std::move(o));
    }

    OwnedNode &operator=(OwnedNode &&o) noexcept {
        if (this != &o) {
            destroy();
            tag = o.tag;
            move_from(std::move(o));
        }
        return *this;
    }

    OwnedNode(const OwnedNode &) = delete;
    OwnedNode &operator=(const OwnedNode &) = delete;

    void destroy() noexcept;
    void move_from(OwnedNode &&o) noexcept;
};

struct OwnedEntry {
    OwnedNode key;
    OwnedNode value;
};

inline void OwnedNode::destroy() noexcept {
    switch (tag) {
        case Tag::Null:
        case Tag::Bool:
        case Tag::Float:
            break;
        case Tag::Int:
        case Tag::Text:
            str.~basic_string();
            break;
        case Tag::Seq:
            seq.~vector();
            break;
        case Tag::Map:
            map.~vector();
            break;
    }
    tag = Tag::Null;
}

inline void OwnedNode::move_from(OwnedNode &&o) noexcept {
    switch (o.tag) {
        case Tag::Null: b = false; break;
        case Tag::Bool: b = o.b; break;
        case Tag::Float: fbits = o.fbits; break;
        case Tag::Int:
        case Tag::Text:
            new (&str) std::string(std::move(o.str));
            break;
        case Tag::Seq:
            new (&seq) std::vector<OwnedNode>(std::move(o.seq));
            break;
        case Tag::Map:
            new (&map) std::vector<OwnedEntry>(std::move(o.map));
            break;
    }
    o.destroy();
}

static OwnedNode scalar_to_owned(const TypedScalar &s) {
    switch (s.kind) {
        case ScalarKind::Null: return OwnedNode::make_null();
        case ScalarKind::Bool: return OwnedNode::make_bool(s.bval);
        case ScalarKind::Float: return OwnedNode::make_float(s.fbits);
        case ScalarKind::Int: return OwnedNode::make_int_view(s.text());
        case ScalarKind::Text: return OwnedNode::make_text_view(s.text());
    }
    return OwnedNode::make_null();
}

static bool same_owned_key(const OwnedNode &a, const OwnedNode &b) noexcept {
    if (a.tag != b.tag) return false;
    switch (a.tag) {
        case OwnedNode::Tag::Null: return true;
        case OwnedNode::Tag::Bool: return a.b == b.b;
        case OwnedNode::Tag::Float: return a.fbits == b.fbits;
        case OwnedNode::Tag::Int:
        case OwnedNode::Tag::Text: return a.str == b.str;
        default: return false;
    }
}

static TypedKeyRef owned_key_ref(const OwnedNode &a) noexcept {
    switch (a.tag) {
        case OwnedNode::Tag::Null: return {ScalarKind::Null, 0, {}};
        case OwnedNode::Tag::Bool: return {ScalarKind::Bool, a.b ? 1ULL : 0ULL, {}};
        case OwnedNode::Tag::Float: return {ScalarKind::Float, a.fbits, {}};
        case OwnedNode::Tag::Int: return {ScalarKind::Int, 0, a.str};
        case OwnedNode::Tag::Text: return {ScalarKind::Text, 0, a.str};
        default: return {ScalarKind::Null, 0, {}};
    }
}

// ============================================================================
// RapidYAML tree helpers + equal-work validation & typing
// ============================================================================

struct RymlTypedTree {
    ryml::Tree tree;
    std::vector<RymlScalar> key_typed;
    std::vector<RymlScalar> val_typed;
    std::string extra_arena;

    RymlScalar store_extra(ScalarKind k, std::string_view sv) {
        RymlScalar s;
        s.kind = k;
        s.flags = 2;
        s.off = uint32_t(extra_arena.size());
        s.len = uint32_t(sv.size());
        extra_arena.append(sv.data(), sv.size());
        return s;
    }

    std::string_view key_text(ryml::id_type id) const noexcept {
        const RymlScalar &s = key_typed[id];
        if (s.flags & 2) return std::string_view(extra_arena.data() + s.off, s.len);
        c4::csubstr raw = tree.key(id);
        return std::string_view(raw.str ? raw.str : "", raw.len);
    }

    std::string_view val_text(ryml::id_type id) const noexcept {
        const RymlScalar &s = val_typed[id];
        if (s.flags & 2) return std::string_view(extra_arena.data() + s.off, s.len);
        c4::csubstr raw = tree.has_val(id) ? tree.val(id) : c4::csubstr{};
        return std::string_view(raw.str ? raw.str : "", raw.len);
    }
};

static inline RymlScalar resolve_ryml_scalar(RymlTypedTree &rt, c4::csubstr raw, bool is_plain, bool is_nil) {
    RymlScalar out;
    if (is_nil && is_plain) {
        out.kind = ScalarKind::Null;
        return out;
    }
    std::string_view sv(raw.str ? raw.str : "", raw.len);
    if (!is_plain) {
        out.kind = ScalarKind::Text;
        return out;
    }
    if (sv.empty()) {
        out.kind = ScalarKind::Null;
        return out;
    }
    if (!may_be_typed(sv[0])) {
        out.kind = ScalarKind::Text;
        return out;
    }
    if (sv == "~" || sv == "null" || sv == "Null" || sv == "NULL") {
        out.kind = ScalarKind::Null;
        return out;
    }
    if (sv == "true" || sv == "True" || sv == "TRUE") {
        out.kind = ScalarKind::Bool;
        out.flags = 1;
        return out;
    }
    if (sv == "false" || sv == "False" || sv == "FALSE") {
        out.kind = ScalarKind::Bool;
        return out;
    }
    int radix = integer_base(sv);
    if (radix != 0) {
        out.kind = ScalarKind::Int;
        size_t sw = (sv[0] == '-' || sv[0] == '+') ? 1 : 0;
        if (radix == 10 && sv[0] != '+' && (sv[sw] != '0' || (sw == 0 && sv.size() == 1))) {
            return out;
        }
        std::string canon = canonical_integer(sv, radix);
        return rt.store_extra(ScalarKind::Int, canon);
    }
    uint64_t fbits = 0;
    if (parse_yaml_float(sv, fbits)) {
        out.kind = ScalarKind::Float;
        out.fbits = fbits;
        return out;
    }
    out.kind = ScalarKind::Text;
    return out;
}

static inline bool same_ryml_key(const RymlTypedTree &rt, ryml::id_type a, ryml::id_type b) noexcept {
    const RymlScalar &sa = rt.key_typed[a];
    const RymlScalar &sb = rt.key_typed[b];
    if (sa.kind != sb.kind) return false;
    switch (sa.kind) {
        case ScalarKind::Null: return true;
        case ScalarKind::Bool: return (sa.flags & 1) == (sb.flags & 1);
        case ScalarKind::Float: return sa.fbits == sb.fbits;
        case ScalarKind::Int:
        case ScalarKind::Text: return rt.key_text(a) == rt.key_text(b);
    }
    return false;
}

static inline TypedKeyRef make_ryml_key_ref(const RymlTypedTree &rt, ryml::id_type id) noexcept {
    const RymlScalar &s = rt.key_typed[id];
    switch (s.kind) {
        case ScalarKind::Null: return {s.kind, 0, {}};
        case ScalarKind::Bool: return {s.kind, uint64_t(s.flags & 1), {}};
        case ScalarKind::Float: return {s.kind, s.fbits, {}};
        case ScalarKind::Int:
        case ScalarKind::Text: return {s.kind, 0, rt.key_text(id)};
    }
    return {ScalarKind::Null, 0, {}};
}

static inline bool is_key_plain(const ryml::Tree &t, ryml::id_type id) noexcept {
    ryml::NodeType ty = t.type(id);
    return !ty.is_key_quoted() && !(ty.m_bits & (ryml::KEY_LITERAL | ryml::KEY_FOLDED));
}

static inline bool is_val_plain(const ryml::Tree &t, ryml::id_type id) noexcept {
    ryml::NodeType ty = t.type(id);
    return !ty.is_val_quoted() && !(ty.m_bits & (ryml::VAL_LITERAL | ryml::VAL_FOLDED));
}

// Check for recursive aliases before calling tree.resolve() (which would otherwise loop/crash)
static void check_no_recursive_aliases(const ryml::Tree &t, ryml::id_type id, std::vector<c4::csubstr> &active_anchors) {
    ryml::NodeType ty = t.type(id);
    if (ty.is_val_ref()) {
        c4::csubstr ref = t.val_ref(id);
        for (c4::csubstr a : active_anchors) {
            if (a == ref) throw ParseError("recursive alias");
        }
    }
    if (ty.is_key_ref()) {
        c4::csubstr ref = t.key_ref(id);
        for (c4::csubstr a : active_anchors) {
            if (a == ref) throw ParseError("recursive alias");
        }
    }
    size_t pushed = 0;
    if (ty.has_val_anchor()) { active_anchors.push_back(t.val_anchor(id)); ++pushed; }
    if (ty.has_key_anchor()) { active_anchors.push_back(t.key_anchor(id)); ++pushed; }
    for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
        check_no_recursive_aliases(t, ch, active_anchors);
    }
    active_anchors.resize(active_anchors.size() - pushed);
}

static void type_and_validate_ryml(RymlTypedTree &rt, ryml::id_type id, uint32_t depth) {
    const ryml::Tree &t = rt.tree;
    ryml::NodeType ty = t.type(id);
    if (ty.is_map()) {
        if (depth >= 64) throw ParseError("depth limit");
        size_t n = 0;
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) ++n;
        if (n <= 32) {
            ryml::id_type seen[32];
            size_t cnt = 0;
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                rt.key_typed[ch] = resolve_ryml_scalar(rt, t.key(ch), is_key_plain(t, ch), t.key_is_null(ch));
                for (size_t i = 0; i < cnt; ++i) {
                    if (same_ryml_key(rt, seen[i], ch)) {
                        throw ParseError("duplicate key");
                    }
                }
                seen[cnt++] = ch;
                type_and_validate_ryml(rt, ch, depth + 1);
            }
        } else {
            // Note: resolve all keys first so extra_arena does not reallocate while TypedKeyRef holds views
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                rt.key_typed[ch] = resolve_ryml_scalar(rt, t.key(ch), is_key_plain(t, ch), t.key_is_null(ch));
            }
            std::unordered_set<TypedKeyRef, TypedKeyHash> seen;
            seen.reserve(n * 2);
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                if (!seen.insert(make_ryml_key_ref(rt, ch)).second) {
                    throw ParseError("duplicate key");
                }
            }
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                type_and_validate_ryml(rt, ch, depth + 1);
            }
        }
    } else if (ty.is_seq()) {
        if (depth >= 64) throw ParseError("depth limit");
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            type_and_validate_ryml(rt, ch, depth + 1);
        }
    } else if (ty.has_val() || (ty.m_bits & ryml::VALNIL) || ty.m_bits == ryml::NOTYPE || ty.is_doc()) {
        rt.val_typed[id] = resolve_ryml_scalar(rt,
                                               t.has_val(id) ? t.val(id) : c4::csubstr{},
                                               is_val_plain(t, id),
                                               !t.has_val(id) || t.val_is_null(id));
    }
}

static void check_input_characters(std::string_view s) {
    // Match YAML 1.2 printable character rule and reject leading/embedded tabs as block indent
    for (size_t i = 0; i < s.size(); ++i) {
        uint8_t ch = uint8_t(s[i]);
        if ((ch < 32 && ch != 9 && ch != 10 && ch != 13) || ch == 127) {
            throw ParseError("invalid control char");
        }
    }
}

static void parse_ryml_equal_work(const std::string &yaml, RymlTypedTree &rt) {
    check_input_characters(yaml);
    ryml::Callbacks cb = make_ryml_callbacks();
    rt.tree = ryml::Tree(cb);
    ryml::parse_in_arena(c4::csubstr(yaml.data(), yaml.size()), &rt.tree);
    if (rt.tree.empty()) throw ParseError("empty tree");
    {
        std::vector<c4::csubstr> active;
        check_no_recursive_aliases(rt.tree, rt.tree.root_id(), active);
    }
    rt.tree.resolve();
    ryml::id_type root = rt.tree.root_id();
    if (rt.tree.is_stream(root)) {
        if (rt.tree.num_children(root) != 1) throw ParseError("expected single doc");
        root = rt.tree.first_child(root);
    }
    size_t cap = rt.tree.capacity();
    rt.key_typed.resize(cap);
    rt.val_typed.resize(cap);
    type_and_validate_ryml(rt, root, 0);
}

static OwnedNode build_owned_from_ryml(const ryml::Tree &t, ryml::id_type id, uint32_t depth) {
    ryml::NodeType ty = t.type(id);
    if (ty.is_map()) {
        if (depth >= 64) throw ParseError("depth limit");
        size_t n = 0;
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) ++n;
        std::vector<OwnedEntry> entries;
        entries.reserve(n);
        if (n <= 32) {
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                TypedScalar ks = resolve_scalar(t.key(ch), is_key_plain(t, ch), t.key_is_null(ch));
                OwnedNode kn = scalar_to_owned(ks);
                for (const auto &prev : entries) {
                    if (same_owned_key(prev.key, kn)) throw ParseError("duplicate key");
                }
                OwnedNode vn = build_owned_from_ryml(t, ch, depth + 1);
                entries.push_back(OwnedEntry{std::move(kn), std::move(vn)});
            }
        } else {
            std::unordered_set<TypedKeyRef, TypedKeyHash> seen;
            seen.reserve(n * 2);
            for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
                TypedScalar ks = resolve_scalar(t.key(ch), is_key_plain(t, ch), t.key_is_null(ch));
                OwnedNode kn = scalar_to_owned(ks);
                OwnedNode vn = build_owned_from_ryml(t, ch, depth + 1);
                entries.push_back(OwnedEntry{std::move(kn), std::move(vn)});
                if (!seen.insert(owned_key_ref(entries.back().key)).second) {
                    throw ParseError("duplicate key");
                }
            }
        }
        return OwnedNode::make_map(std::move(entries));
    } else if (ty.is_seq()) {
        if (depth >= 64) throw ParseError("depth limit");
        size_t n = 0;
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) ++n;
        std::vector<OwnedNode> items;
        items.reserve(n);
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            items.push_back(build_owned_from_ryml(t, ch, depth + 1));
        }
        return OwnedNode::make_seq(std::move(items));
    } else {
        TypedScalar vs = resolve_scalar(t.has_val(id) ? t.val(id) : c4::csubstr{},
                                        is_val_plain(t, id),
                                        !t.has_val(id) || t.val_is_null(id));
        return scalar_to_owned(vs);
    }
}

static OwnedNode parse_owned_equal_work(const std::string &yaml) {
    check_input_characters(yaml);
    ryml::Callbacks cb = make_ryml_callbacks();
    ryml::Tree tree(cb);
    ryml::parse_in_arena(c4::csubstr(yaml.data(), yaml.size()), &tree);
    if (tree.empty()) throw ParseError("empty tree");
    {
        std::vector<c4::csubstr> active;
        check_no_recursive_aliases(tree, tree.root_id(), active);
    }
    tree.resolve();
    ryml::id_type root = tree.root_id();
    if (tree.is_stream(root)) {
        if (tree.num_children(root) != 1) throw ParseError("expected single doc");
        root = tree.first_child(root);
    }
    return build_owned_from_ryml(tree, root, 0);
}

// ============================================================================
// Deterministic replacement templates & prune/replace edits
// Must match hirsel/main.hirsel byte-for-byte!
// ============================================================================

static OwnedNode make_replacement_owned(uint16_t tpl_id, uint32_t seed) {
    uint16_t k = tpl_id % 3;
    std::string s_str = std::to_string(seed);
    if (k == 0) {
        std::vector<OwnedNode> seq;
        seq.reserve(3);
        seq.push_back(OwnedNode::make_int(std::to_string(uint64_t(seed) + 1)));
        seq.push_back(OwnedNode::make_int(std::to_string(uint64_t(seed) + 2)));
        seq.push_back(OwnedNode::make_int(std::to_string(uint64_t(seed) + 3)));

        std::vector<OwnedEntry> m;
        m.reserve(4);
        m.push_back({OwnedNode::make_text("tag"), OwnedNode::make_text("rep-" + s_str)});
        m.push_back({OwnedNode::make_text("nums"), OwnedNode::make_seq(std::move(seq))});
        m.push_back({OwnedNode::make_text("note"), OwnedNode::make_text("replaced-payload-" + s_str + "-extra-long-owned-buffer")});
        double f = double(seed % 10000u) * 0.25;
        uint64_t fbits = 0; std::memcpy(&fbits, &f, 8);
        m.push_back({OwnedNode::make_text("score"), OwnedNode::make_float(fbits)});
        return OwnedNode::make_map(std::move(m));
    } else if (k == 1) {
        std::vector<OwnedEntry> inner;
        inner.reserve(2);
        inner.push_back({OwnedNode::make_text("id"), OwnedNode::make_int(s_str)});
        inner.push_back({OwnedNode::make_text("ok"), OwnedNode::make_bool((seed & 1u) != 0)});

        std::vector<OwnedNode> seq;
        seq.reserve(4);
        seq.push_back(OwnedNode::make_null());
        seq.push_back(OwnedNode::make_bool((seed & 2u) != 0));
        seq.push_back(OwnedNode::make_text("long-seq-item-" + s_str + "-abcdefghijklmnopqrstuvwxyz"));
        seq.push_back(OwnedNode::make_map(std::move(inner)));
        return OwnedNode::make_seq(std::move(seq));
    } else {
        std::vector<OwnedEntry> inner;
        inner.reserve(2);
        inner.push_back({OwnedNode::make_text("a"), OwnedNode::make_int(std::to_string(uint64_t(seed) * 3))});
        inner.push_back({OwnedNode::make_text("b"), OwnedNode::make_text("v-" + s_str)});

        std::vector<OwnedNode> seq;
        seq.reserve(2);
        seq.push_back(OwnedNode::make_text("x-" + s_str));
        seq.push_back(OwnedNode::make_text("y-" + s_str));

        std::vector<OwnedEntry> m;
        m.reserve(2);
        m.push_back({OwnedNode::make_text("meta"), OwnedNode::make_map(std::move(inner))});
        m.push_back({OwnedNode::make_text("tags"), OwnedNode::make_seq(std::move(seq))});
        return OwnedNode::make_map(std::move(m));
    }
}

static void apply_edits_owned(OwnedNode &root, const std::vector<EditOp> &edits) {
    for (const auto &e : edits) {
        OwnedNode *cur = &root;
        for (uint32_t step : e.path) {
            if (cur->tag == OwnedNode::Tag::Seq) cur = &cur->seq[step];
            else cur = &cur->map[step].value;
        }
        if (e.op == 0) {
            if (cur->tag == OwnedNode::Tag::Seq) {
                cur->seq.erase(cur->seq.begin() + ptrdiff_t(e.child_idx));
            } else {
                cur->map.erase(cur->map.begin() + ptrdiff_t(e.child_idx));
            }
        } else {
            OwnedNode rep = make_replacement_owned(e.tpl_id, e.seed);
            if (cur->tag == OwnedNode::Tag::Seq) {
                cur->seq[e.child_idx] = std::move(rep);
            } else {
                cur->map[e.child_idx].value = std::move(rep);
            }
        }
    }
}

static void ensure_typed_capacity(RymlTypedTree &rt) {
    size_t cap = rt.tree.capacity();
    if (rt.key_typed.size() < cap) rt.key_typed.resize(cap);
    if (rt.val_typed.size() < cap) rt.val_typed.resize(cap);
}

static RymlScalar make_text_scalar(RymlTypedTree &rt, std::string_view s) {
    return rt.store_extra(ScalarKind::Text, s);
}

static RymlScalar make_int_scalar(RymlTypedTree &rt, std::string_view s) {
    return rt.store_extra(ScalarKind::Int, s);
}

static RymlScalar make_bool_scalar(bool b) noexcept {
    RymlScalar t;
    t.kind = ScalarKind::Bool;
    t.flags = b ? 1 : 0;
    return t;
}

static RymlScalar make_float_scalar(uint64_t fbits) noexcept {
    RymlScalar t;
    t.kind = ScalarKind::Float;
    t.fbits = fbits;
    return t;
}

static RymlScalar make_null_scalar() noexcept {
    return RymlScalar{};
}

static void populate_replacement_ryml(RymlTypedTree &rt, ryml::id_type node_id, uint16_t tpl_id, uint32_t seed) {
    ryml::Tree &t = rt.tree;
    // Preserve key if node_id is inside a MAP
    bool has_k = t.has_key(node_id);
    RymlScalar saved_k = has_k ? rt.key_typed[node_id] : RymlScalar{};
    c4::csubstr raw_k = has_k ? t.key(node_id) : c4::csubstr{};

    t.remove_children(node_id);
    uint16_t k = tpl_id % 3;
    std::string s_str = std::to_string(seed);

    auto add_kv = [&](ryml::id_type parent, const char *key, RymlScalar val_ts) {
        ryml::id_type ch = t.append_child(parent);
        t.set_key(ch, c4::to_csubstr(key));
        t.set_val(ch, c4::csubstr{});
        ensure_typed_capacity(rt);
        rt.key_typed[ch] = make_text_scalar(rt, key);
        rt.val_typed[ch] = val_ts;
        return ch;
    };
    auto add_seq_item = [&](ryml::id_type parent, RymlScalar val_ts) {
        ryml::id_type ch = t.append_child(parent);
        t.set_val(ch, c4::csubstr{});
        ensure_typed_capacity(rt);
        rt.val_typed[ch] = val_ts;
        return ch;
    };

    if (k == 0) {
        t.change_type(node_id, ryml::MAP | (has_k ? ryml::KEY : ryml::NOTYPE));
        if (has_k) t.set_key(node_id, raw_k);
        add_kv(node_id, "tag", make_text_scalar(rt, "rep-" + s_str));
        ryml::id_type nums = t.append_child(node_id);
        t.set_key(nums, "nums");
        t.set_seq(nums);
        ensure_typed_capacity(rt);
        rt.key_typed[nums] = make_text_scalar(rt, "nums");
        add_seq_item(nums, make_int_scalar(rt, std::to_string(uint64_t(seed) + 1)));
        add_seq_item(nums, make_int_scalar(rt, std::to_string(uint64_t(seed) + 2)));
        add_seq_item(nums, make_int_scalar(rt, std::to_string(uint64_t(seed) + 3)));
        add_kv(node_id, "note", make_text_scalar(rt, "replaced-payload-" + s_str + "-extra-long-owned-buffer"));
        double f = double(seed % 10000u) * 0.25;
        uint64_t fbits = 0; std::memcpy(&fbits, &f, 8);
        add_kv(node_id, "score", make_float_scalar(fbits));
    } else if (k == 1) {
        t.change_type(node_id, ryml::SEQ | (has_k ? ryml::KEY : ryml::NOTYPE));
        if (has_k) t.set_key(node_id, raw_k);
        add_seq_item(node_id, make_null_scalar());
        add_seq_item(node_id, make_bool_scalar((seed & 2u) != 0));
        add_seq_item(node_id, make_text_scalar(rt, "long-seq-item-" + s_str + "-abcdefghijklmnopqrstuvwxyz"));
        ryml::id_type inner = t.append_child(node_id);
        t.set_map(inner);
        ensure_typed_capacity(rt);
        add_kv(inner, "id", make_int_scalar(rt, s_str));
        add_kv(inner, "ok", make_bool_scalar((seed & 1u) != 0));
    } else {
        t.change_type(node_id, ryml::MAP | (has_k ? ryml::KEY : ryml::NOTYPE));
        if (has_k) t.set_key(node_id, raw_k);
        ryml::id_type inner = t.append_child(node_id);
        t.set_key(inner, "meta");
        t.set_map(inner);
        ensure_typed_capacity(rt);
        rt.key_typed[inner] = make_text_scalar(rt, "meta");
        add_kv(inner, "a", make_int_scalar(rt, std::to_string(uint64_t(seed) * 3)));
        add_kv(inner, "b", make_text_scalar(rt, "v-" + s_str));

        ryml::id_type tags = t.append_child(node_id);
        t.set_key(tags, "tags");
        t.set_seq(tags);
        ensure_typed_capacity(rt);
        rt.key_typed[tags] = make_text_scalar(rt, "tags");
        add_seq_item(tags, make_text_scalar(rt, "x-" + s_str));
        add_seq_item(tags, make_text_scalar(rt, "y-" + s_str));
    }
    if (has_k) {
        ensure_typed_capacity(rt);
        rt.key_typed[node_id] = saved_k;
    }
}

static ryml::id_type nth_child(const ryml::Tree &t, ryml::id_type parent, uint32_t idx) {
    ryml::id_type ch = t.first_child(parent);
    for (uint32_t i = 0; i < idx; ++i) ch = t.next_sibling(ch);
    return ch;
}

static void apply_edits_ryml(RymlTypedTree &rt, const std::vector<EditOp> &edits) {
    ryml::id_type root = rt.tree.root_id();
    if (rt.tree.is_stream(root)) root = rt.tree.first_child(root);
    for (const auto &e : edits) {
        ryml::id_type cur = root;
        for (uint32_t step : e.path) {
            cur = nth_child(rt.tree, cur, step);
        }
        ryml::id_type target = nth_child(rt.tree, cur, e.child_idx);
        if (e.op == 0) {
            rt.tree.remove(target);
        } else {
            populate_replacement_ryml(rt, target, e.tpl_id, e.seed);
        }
    }
}

// ============================================================================
// Canonical digest & counts (outside timed window)
// ============================================================================

struct TreeCounts {
    uint64_t nodes = 0;
    uint64_t keys = 0;
    uint64_t scalars = 0;
};

static void hash_ryml_scalar(Sha256 &h, const RymlScalar &s, std::string_view sv, TreeCounts &c) {
    c.nodes += 1;
    c.scalars += 1;
    switch (s.kind) {
        case ScalarKind::Null:
            h.update_u8(0x00);
            break;
        case ScalarKind::Bool:
            h.update_u8(0x01);
            h.update_u8((s.flags & 1) ? 1 : 0);
            break;
        case ScalarKind::Int:
            h.update_u8(0x02);
            h.update_u64_le(sv.size());
            h.update(sv.data(), sv.size());
            break;
        case ScalarKind::Float:
            h.update_u8(0x03);
            h.update_u64_le(s.fbits);
            break;
        case ScalarKind::Text:
            h.update_u8(0x04);
            h.update_u64_le(sv.size());
            h.update(sv.data(), sv.size());
            break;
    }
}

static void hash_ryml_node(Sha256 &h, const RymlTypedTree &rt, ryml::id_type id, TreeCounts &c) {
    const ryml::Tree &t = rt.tree;
    ryml::NodeType ty = t.type(id);
    if (ty.is_seq()) {
        c.nodes += 1;
        uint64_t n = 0;
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) ++n;
        h.update_u8(0x05);
        h.update_u64_le(n);
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            hash_ryml_node(h, rt, ch, c);
        }
    } else if (ty.is_map()) {
        c.nodes += 1;
        uint64_t n = 0;
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) ++n;
        h.update_u8(0x06);
        h.update_u64_le(n);
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            c.keys += 1;
            hash_ryml_scalar(h, rt.key_typed[ch], rt.key_text(ch), c);
            hash_ryml_node(h, rt, ch, c);
        }
    } else {
        hash_ryml_scalar(h, rt.val_typed[id], rt.val_text(id), c);
    }
}

static void hash_owned_node(Sha256 &h, const OwnedNode &n, TreeCounts &c) {
    c.nodes += 1;
    switch (n.tag) {
        case OwnedNode::Tag::Null:
            c.scalars += 1;
            h.update_u8(0x00);
            break;
        case OwnedNode::Tag::Bool:
            c.scalars += 1;
            h.update_u8(0x01);
            h.update_u8(n.b ? 1 : 0);
            break;
        case OwnedNode::Tag::Int:
            c.scalars += 1;
            h.update_u8(0x02);
            h.update_u64_le(n.str.size());
            h.update(n.str.data(), n.str.size());
            break;
        case OwnedNode::Tag::Float:
            c.scalars += 1;
            h.update_u8(0x03);
            h.update_u64_le(n.fbits);
            break;
        case OwnedNode::Tag::Text:
            c.scalars += 1;
            h.update_u8(0x04);
            h.update_u64_le(n.str.size());
            h.update(n.str.data(), n.str.size());
            break;
        case OwnedNode::Tag::Seq:
            h.update_u8(0x05);
            h.update_u64_le(n.seq.size());
            for (const auto &it : n.seq) hash_owned_node(h, it, c);
            break;
        case OwnedNode::Tag::Map:
            h.update_u8(0x06);
            h.update_u64_le(n.map.size());
            for (const auto &kv : n.map) {
                c.keys += 1;
                hash_owned_node(h, kv.key, c);
                hash_owned_node(h, kv.value, c);
            }
            break;
    }
}

// Counting destructor check pass (outside the timed window)
static uint64_t destroy_counting_owned(OwnedNode &n) {
    uint64_t cnt = 1;
    if (n.tag == OwnedNode::Tag::Seq) {
        for (auto &it : n.seq) cnt += destroy_counting_owned(it);
    } else if (n.tag == OwnedNode::Tag::Map) {
        for (auto &kv : n.map) {
            cnt += destroy_counting_owned(kv.key);
            cnt += destroy_counting_owned(kv.value);
        }
    }
    n.destroy();
    return cnt;
}

static uint64_t count_ryml_subtree(const ryml::Tree &t, ryml::id_type id) {
    uint64_t cnt = 1;
    if (t.is_map(id)) {
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            cnt += 1 + count_ryml_subtree(t, ch);
        }
    } else if (t.is_seq(id)) {
        for (ryml::id_type ch = t.first_child(id); ch != ryml::NONE; ch = t.next_sibling(ch)) {
            cnt += count_ryml_subtree(t, ch);
        }
    }
    return cnt;
}

struct CheckSummary {
    std::string pre_digest;
    std::string post_digest;
    TreeCounts pre;
    TreeCounts post;
    uint64_t destroyed = 0;
};

static CheckSummary check_ryml_pack(const std::vector<PackDoc> &docs, bool print_per_doc) {
    Sha256 pre_all, post_all;
    TreeCounts pre_c, post_c;
    uint64_t destroyed = 0;
    for (const auto &d : docs) {
        RymlTypedTree rt;
        parse_ryml_equal_work(d.yaml, rt);
        ryml::id_type root = rt.tree.root_id();
        if (rt.tree.is_stream(root)) root = rt.tree.first_child(root);
        Sha256 dh_pre;
        TreeCounts c1;
        hash_ryml_node(dh_pre, rt, root, c1);
        std::string hex1 = dh_pre.hex();
        pre_all.update(hex1.data(), hex1.size());
        pre_c.nodes += c1.nodes; pre_c.keys += c1.keys; pre_c.scalars += c1.scalars;

        apply_edits_ryml(rt, d.edits);
        root = rt.tree.root_id();
        if (rt.tree.is_stream(root)) root = rt.tree.first_child(root);
        Sha256 dh_post;
        TreeCounts c2;
        hash_ryml_node(dh_post, rt, root, c2);
        std::string hex2 = dh_post.hex();
        post_all.update(hex2.data(), hex2.size());
        post_c.nodes += c2.nodes; post_c.keys += c2.keys; post_c.scalars += c2.scalars;
        destroyed += count_ryml_subtree(rt.tree, root);

        if (print_per_doc) {
            std::cout << d.id << " " << hex1 << " " << hex2 << " "
                      << c1.nodes << " " << c1.keys << " " << c1.scalars << " "
                      << c2.nodes << " " << c2.keys << " " << c2.scalars << "\n";
        }
    }
    return {pre_all.hex(), post_all.hex(), pre_c, post_c, destroyed};
}

static CheckSummary check_owned_pack(const std::vector<PackDoc> &docs, bool print_per_doc) {
    Sha256 pre_all, post_all;
    TreeCounts pre_c, post_c;
    uint64_t destroyed = 0;
    for (const auto &d : docs) {
        OwnedNode root = parse_owned_equal_work(d.yaml);
        Sha256 dh_pre;
        TreeCounts c1;
        hash_owned_node(dh_pre, root, c1);
        std::string hex1 = dh_pre.hex();
        pre_all.update(hex1.data(), hex1.size());
        pre_c.nodes += c1.nodes; pre_c.keys += c1.keys; pre_c.scalars += c1.scalars;

        apply_edits_owned(root, d.edits);
        Sha256 dh_post;
        TreeCounts c2;
        hash_owned_node(dh_post, root, c2);
        std::string hex2 = dh_post.hex();
        post_all.update(hex2.data(), hex2.size());
        post_c.nodes += c2.nodes; post_c.keys += c2.keys; post_c.scalars += c2.scalars;

        destroyed += destroy_counting_owned(root);

        if (print_per_doc) {
            std::cout << d.id << " " << hex1 << " " << hex2 << " "
                      << c1.nodes << " " << c1.keys << " " << c1.scalars << " "
                      << c2.nodes << " " << c2.keys << " " << c2.scalars << "\n";
        }
    }
    return {pre_all.hex(), post_all.hex(), pre_c, post_c, destroyed};
}

} // namespace

int main(int argc, char **argv) {
    try {
        if (argc < 3) {
            std::cerr << "usage:\n"
                      << "  peer job <rapidyaml|owned|rapidyaml-plain> <pack> <rounds> [--perf-fifo ctl ack]\n"
                      << "  peer teardown <owned|rapidyaml> <pack> <rounds> [--perf-fifo ctl ack]\n"
                      << "  peer dump <rapidyaml|owned> <pack>\n"
                      << "  peer check-emit <emit-pack>\n"
                      << "  peer check-refuse <refuse-pack>\n";
            return 2;
        }
        std::string cmd = argv[1];

        if (cmd == "check-refuse") {
            auto cases = load_refuse_pack(argv[2]);
            uint64_t refused = 0;
            for (const auto &c : cases) {
                bool ok = false;
                try {
                    RymlTypedTree rt;
                    parse_ryml_equal_work(c.yaml, rt);
                    ok = true;
                } catch (const std::exception &) {
                    ok = false;
                }
                if (ok) {
                    std::cerr << "refuse FAILED (rapidyaml accepted): " << c.name << "\n";
                    return 1;
                }
                try {
                    OwnedNode n = parse_owned_equal_work(c.yaml);
                    (void)n;
                    ok = true;
                } catch (const std::exception &) {
                    ok = false;
                }
                if (ok) {
                    std::cerr << "refuse FAILED (owned accepted): " << c.name << "\n";
                    return 1;
                }
                refused += 1;
            }
            std::cout << "{\"refused\":" << refused << ",\"total\":" << cases.size() << "}\n";
            return 0;
        }

        if (cmd == "check-emit") {
            auto docs = load_pack(argv[2]);
            Sha256 all;
            TreeCounts tot;
            for (const auto &d : docs) {
                RymlTypedTree rt;
                parse_ryml_equal_work(d.yaml, rt);
                ryml::id_type root = rt.tree.root_id();
                if (rt.tree.is_stream(root)) root = rt.tree.first_child(root);
                Sha256 dh;
                TreeCounts c;
                hash_ryml_node(dh, rt, root, c);
                std::string hex = dh.hex();
                all.update(hex.data(), hex.size());
                tot.nodes += c.nodes; tot.keys += c.keys; tot.scalars += c.scalars;
            }
            std::cout << "{\"docs\":" << docs.size()
                      << ",\"nodes\":" << tot.nodes
                      << ",\"keys\":" << tot.keys
                      << ",\"scalars\":" << tot.scalars
                      << ",\"digest\":\"" << all.hex() << "\"}\n";
            return 0;
        }

        if (cmd == "dump") {
            if (argc < 4) return 2;
            std::string eng = argv[2];
            auto docs = load_pack(argv[3]);
            if (eng == "rapidyaml") check_ryml_pack(docs, true);
            else if (eng == "owned") check_owned_pack(docs, true);
            else return 2;
            return 0;
        }

        if (argc < 5) return 2;
        std::string engine = argv[2];
        std::string pack_path = argv[3];
        uint64_t rounds = std::stoull(argv[4]);
        if (rounds == 0) return 2;

        PerfFifo fifo;
        if (argc >= 8 && std::string(argv[5]) == "--perf-fifo") {
            fifo.init(argv[6], argv[7]);
        }

        auto docs = load_pack(pack_path);
        CheckSummary chk = (engine == "owned") ? check_owned_pack(docs, false) : check_ryml_pack(docs, false);
        if (chk.destroyed != chk.post.nodes) {
            std::cerr << "destroyed node count mismatch: " << chk.destroyed << " vs " << chk.post.nodes << "\n";
            return 1;
        }

        uint64_t sink = 0;
        uint64_t kernel_ns = 0;

        if (cmd == "job") {
            if (engine == "rapidyaml") {
                fifo.send("enable\n");
                uint64_t t0 = mono_ns();
                for (uint64_t r = 0; r < rounds; ++r) {
                    for (const auto &d : docs) {
                        RymlTypedTree rt;
                        parse_ryml_equal_work(d.yaml, rt);
                        apply_edits_ryml(rt, d.edits);
                        sink += rt.tree.size();
                    }
                }
                asm volatile("" : "+r"(sink) : : "memory");
                kernel_ns = mono_ns() - t0;
                fifo.send("disable\n");
            } else if (engine == "owned") {
                fifo.send("enable\n");
                uint64_t t0 = mono_ns();
                for (uint64_t r = 0; r < rounds; ++r) {
                    for (const auto &d : docs) {
                        OwnedNode root = parse_owned_equal_work(d.yaml);
                        apply_edits_owned(root, d.edits);
                        sink += (root.tag == OwnedNode::Tag::Map ? root.map.size() : root.seq.size());
                    }
                }
                asm volatile("" : "+r"(sink) : : "memory");
                kernel_ns = mono_ns() - t0;
                fifo.send("disable\n");
            } else if (engine == "rapidyaml-plain") {
                ryml::Callbacks cb = make_ryml_callbacks();
                fifo.send("enable\n");
                uint64_t t0 = mono_ns();
                for (uint64_t r = 0; r < rounds; ++r) {
                    for (const auto &d : docs) {
                        ryml::Tree tree(cb);
                        ryml::parse_in_arena(c4::csubstr(d.yaml.data(), d.yaml.size()), &tree);
                        sink += tree.size();
                    }
                }
                asm volatile("" : "+r"(sink) : : "memory");
                kernel_ns = mono_ns() - t0;
                fifo.send("disable\n");
            } else {
                std::cerr << "unknown job engine: " << engine << "\n";
                return 2;
            }
            uint64_t total_docs = rounds * docs.size();
            uint64_t total_nodes = rounds * chk.pre.nodes;
            std::cout << "{\"rounds\":" << rounds
                      << ",\"docs\":" << total_docs
                      << ",\"nodes\":" << total_nodes
                      << ",\"pre_nodes\":" << chk.pre.nodes
                      << ",\"post_nodes\":" << chk.post.nodes
                      << ",\"pre_keys\":" << chk.pre.keys
                      << ",\"post_keys\":" << chk.post.keys
                      << ",\"pre_scalars\":" << chk.pre.scalars
                      << ",\"post_scalars\":" << chk.post.scalars
                      << ",\"destroyed_nodes\":" << chk.destroyed
                      << ",\"pre_digest\":\"" << chk.pre_digest << "\""
                      << ",\"post_digest\":\"" << chk.post_digest << "\""
                      << ",\"sink\":" << (sink != 0 ? 1 : 0)
                      << ",\"kernel_ns\":" << kernel_ns << "}\n";
            return 0;
        } else if (cmd == "teardown") {
            if (engine == "owned") {
                std::vector<std::vector<OwnedNode>> batches;
                batches.reserve(rounds);
                for (uint64_t r = 0; r < rounds; ++r) {
                    std::vector<OwnedNode> trees;
                    trees.reserve(docs.size());
                    for (const auto &d : docs) {
                        OwnedNode root = parse_owned_equal_work(d.yaml);
                        apply_edits_owned(root, d.edits);
                        trees.push_back(std::move(root));
                    }
                    batches.push_back(std::move(trees));
                }
                auto *ptr = &batches;
                asm volatile("" : "+r"(ptr) : : "memory");
                fifo.send("enable\n");
                uint64_t t0 = mono_ns();
                ptr->clear();
                ptr->shrink_to_fit();
                asm volatile("" : : "r"(ptr) : "memory");
                kernel_ns = mono_ns() - t0;
                fifo.send("disable\n");
            } else if (engine == "rapidyaml") {
                std::vector<std::vector<RymlTypedTree>> batches;
                batches.reserve(rounds);
                for (uint64_t r = 0; r < rounds; ++r) {
                    std::vector<RymlTypedTree> trees;
                    trees.reserve(docs.size());
                    for (const auto &d : docs) {
                        RymlTypedTree rt;
                        parse_ryml_equal_work(d.yaml, rt);
                        apply_edits_ryml(rt, d.edits);
                        trees.push_back(std::move(rt));
                    }
                    batches.push_back(std::move(trees));
                }
                auto *ptr = &batches;
                asm volatile("" : "+r"(ptr) : : "memory");
                fifo.send("enable\n");
                uint64_t t0 = mono_ns();
                ptr->clear();
                ptr->shrink_to_fit();
                asm volatile("" : : "r"(ptr) : "memory");
                kernel_ns = mono_ns() - t0;
                fifo.send("disable\n");
            } else {
                std::cerr << "unknown teardown engine: " << engine << "\n";
                return 2;
            }
            uint64_t total_docs = rounds * docs.size();
            uint64_t total_nodes = rounds * chk.post.nodes;
            std::cout << "{\"rounds\":" << rounds
                      << ",\"docs\":" << total_docs
                      << ",\"nodes\":" << total_nodes
                      << ",\"pre_nodes\":" << chk.pre.nodes
                      << ",\"post_nodes\":" << chk.post.nodes
                      << ",\"pre_keys\":" << chk.pre.keys
                      << ",\"post_keys\":" << chk.post.keys
                      << ",\"pre_scalars\":" << chk.pre.scalars
                      << ",\"post_scalars\":" << chk.post.scalars
                      << ",\"destroyed_nodes\":" << chk.destroyed
                      << ",\"pre_digest\":\"" << chk.pre_digest << "\""
                      << ",\"post_digest\":\"" << chk.post_digest << "\""
                      << ",\"kernel_ns\":" << kernel_ns << "}\n";
            return 0;
        }

        std::cerr << "unknown command: " << cmd << "\n";
        return 2;
    } catch (const std::exception &ex) {
        std::cerr << "error: " << ex.what() << "\n";
        return 1;
    }
}
