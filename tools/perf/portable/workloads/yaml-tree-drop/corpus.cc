#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <memory>
#include <sstream>
#include <string>
#include <unordered_set>
#include <vector>

namespace {

struct SplitMix64 {
    uint64_t state;
    explicit SplitMix64(uint64_t seed) : state(seed) {}
    uint64_t next() {
        uint64_t z = (state += 0x9e3779b97f4a7c15ULL);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
        return z ^ (z >> 31);
    }
    uint64_t range(uint64_t n) { return next() % n; }
};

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

static std::string sha256_bytes(const void *data, size_t n) {
    Sha256 s;
    s.update(data, n);
    return s.hex();
}

enum class Kind : uint8_t {
    Null,
    Bool,
    Int,
    Float,
    Text,
    Seq,
    Map,
    Alias
};

enum class TextStyle : uint8_t {
    Plain,
    Single,
    Double,
    Literal
};

struct GenNode {
    Kind kind = Kind::Null;
    TextStyle style = TextStyle::Plain;
    bool flow = false;
    std::string raw;       // YAML spelling for scalar, or anchor name for Alias
    std::string anchor;    // optional anchor name attached to this node
    std::vector<GenNode> items;
    std::vector<std::pair<GenNode, GenNode>> entries;

    // Derived after alias expansion
    uint32_t expanded_nodes = 1;
    uint32_t expanded_depth = 0;
};

struct AnchorInfo {
    std::string name;
    uint32_t nodes = 0;
    uint32_t depth = 0;
    GenNode skeleton; // copy of expanded structure for edit generation
};

struct ScalarStats {
    uint64_t nulls = 0;
    uint64_t bools = 0;
    uint64_t ints = 0;
    uint64_t floats = 0;
    uint64_t texts = 0;
    uint64_t seqs = 0;
    uint64_t maps = 0;
    uint64_t aliases = 0;
    uint64_t expanded_nodes = 0;
    uint64_t yaml_bytes = 0;
    uint64_t max_doc_nodes = 0;
    uint64_t edits = 0;
};

struct EditOp {
    uint8_t op = 0;        // 0 = Prune, 1 = Replace
    uint16_t tpl_id = 0;
    uint32_t child_idx = 0;
    uint32_t seed = 0;
    std::vector<uint32_t> path;
};

static std::string make_plain_word(SplitMix64 &rng, bool long_str) {
    static const char *words[] = {
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
        "india", "juliet", "kilo", "lima", "mike", "november", "oscar", "papa",
        "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray",
        "service", "worker", "config", "manifest", "packet", "cluster", "region", "tenant"
    };
    std::string out = words[rng.range(32)];
    out += '-';
    out += std::to_string(rng.range(10000));
    if (long_str) {
        size_t target = 48 + rng.range(180);
        while (out.size() < target) {
            out += '_';
            out += words[rng.range(32)];
            out += std::to_string(rng.range(997));
        }
    }
    return out;
}

static std::string make_double_escaped(SplitMix64 &rng, bool long_str) {
    std::string out = "\"";
    static const char *frags[] = {
        "line1\\nline2", "tab\\there", "quote\\\"in\\\"text", "slash\\\\path",
        "cr\\rnext", "hex\\x41\\x7a", "utf8\\u00e9\\u03bb", "mixed\\n\\t\\\"ok\\\""
    };
    out += frags[rng.range(8)];
    out += '-';
    out += std::to_string(rng.range(1000));
    if (long_str) {
        size_t target = 56 + rng.range(160);
        while (out.size() < target) {
            out += ' ';
            out += frags[rng.range(8)];
            out += '_';
            out += std::to_string(rng.range(999));
        }
    }
    out += '"';
    return out;
}

static std::string make_single_quoted(SplitMix64 &rng, bool long_str) {
    static const char *tricky[] = {
        "it''s fine", "true", "false", "null", "~", "42", "0x10", "3.14",
        "a: b", "#not-comment", "- item", "key: ''val''"
    };
    std::string out = "'";
    out += tricky[rng.range(12)];
    if (long_str) {
        size_t target = 48 + rng.range(120);
        while (out.size() < target) {
            out += " / ";
            out += tricky[rng.range(12)];
        }
    }
    out += "'";
    return out;
}

static std::string make_literal_block(SplitMix64 &rng) {
    int lines = 2 + int(rng.range(4));
    std::string out;
    for (int i = 0; i < lines; ++i) {
        if (i > 0) out += '\n';
        out += make_plain_word(rng, (rng.next() & 3u) == 0);
        out += " seg ";
        out += std::to_string(i);
    }
    return out;
}

static GenNode make_scalar(SplitMix64 &rng, bool allow_literal) {
    GenNode n;
    uint64_t r = rng.range(100);
    if (r < 8) {
        n.kind = Kind::Null;
        static const char *sp[] = {"null", "~", "Null", "NULL"};
        n.raw = sp[rng.range(4)];
    } else if (r < 20) {
        n.kind = Kind::Bool;
        static const char *sp[] = {"true", "false", "True", "False", "TRUE", "FALSE"};
        n.raw = sp[rng.range(6)];
    } else if (r < 42) {
        n.kind = Kind::Int;
        uint64_t sub = rng.range(10);
        if (sub < 5) {
            int64_t v = int64_t(rng.next() % 2000000ULL) - 1000000;
            n.raw = std::to_string(v);
        } else if (sub == 5) {
            n.raw = "+" + std::to_string(rng.range(100000));
        } else if (sub == 6) {
            std::ostringstream oss;
            oss << "0x" << std::hex << (rng.next() & 0xfffffffULL);
            n.raw = oss.str();
        } else if (sub == 7) {
            std::ostringstream oss;
            oss << "0o" << std::oct << (rng.next() & 0xffffffULL);
            n.raw = oss.str();
        } else if (sub == 8) {
            n.raw = "0";
        } else {
            // Big integer beyond 64-bit signed range
            n.raw = (rng.next() & 1u ? "-" : "") + std::to_string(1000000000000000000ULL + rng.range(8999999999999999999ULL)) +
                    std::to_string(1000000000ULL + rng.range(8999999999ULL));
        }
    } else if (r < 60) {
        n.kind = Kind::Float;
        uint64_t sub = rng.range(12);
        if (sub == 0) n.raw = "0.0";
        else if (sub == 1) n.raw = "-0.0";
        else if (sub == 2) n.raw = ".inf";
        else if (sub == 3) n.raw = "-.inf";
        else if (sub == 4) n.raw = ".nan";
        else if (sub == 5) n.raw = ".NaN";
        else if (sub == 6) n.raw = "+.Inf";
        else if (sub < 9) {
            int64_t whole = int64_t(rng.range(20000)) - 10000;
            uint64_t frac = rng.range(1000000);
            n.raw = std::to_string(whole) + "." + std::to_string(frac);
        } else {
            int64_t mant = 1 + int64_t(rng.range(99999));
            int exp = int(rng.range(25)) - 12;
            std::string sign = (rng.next() & 1u) ? "-" : "";
            std::string esign = exp >= 0 ? "+" : "";
            n.raw = sign + std::to_string(mant / 10000) + "." + std::to_string(mant % 10000) +
                    ((rng.next() & 1u) ? "e" : "E") + esign + std::to_string(exp);
        }
    } else {
        n.kind = Kind::Text;
        uint64_t sub = rng.range(20);
        if (sub < 7) {
            n.style = TextStyle::Plain;
            n.raw = make_plain_word(rng, false);
        } else if (sub < 12) {
            n.style = TextStyle::Plain;
            n.raw = make_plain_word(rng, true);
        } else if (sub < 15) {
            n.style = TextStyle::Single;
            n.raw = make_single_quoted(rng, (rng.next() & 1u) != 0);
        } else if (sub < 18 || !allow_literal) {
            n.style = TextStyle::Double;
            n.raw = make_double_escaped(rng, (rng.next() & 1u) != 0);
        } else {
            n.style = TextStyle::Literal;
            n.raw = make_literal_block(rng);
        }
    }
    n.expanded_nodes = 1;
    n.expanded_depth = 0;
    return n;
}

static GenNode make_unique_key(SplitMix64 &rng, uint32_t idx, std::unordered_set<std::string> &used) {
    GenNode k;
    uint64_t sub = rng.range(20);
    if (sub < 11) {
        k.kind = Kind::Text;
        k.style = TextStyle::Plain;
        k.raw = "k" + std::to_string(idx) + "_" + make_plain_word(rng, false);
        used.insert("T:" + k.raw);
    } else if (sub < 14) {
        k.kind = Kind::Text;
        k.style = TextStyle::Plain;
        k.raw = "longkey_" + std::to_string(idx) + "_" + make_plain_word(rng, true);
        used.insert("T:" + k.raw);
    } else if (sub < 16) {
        k.kind = Kind::Text;
        k.style = TextStyle::Single;
        std::string inner = "sq_" + std::to_string(idx) + "_''key''";
        k.raw = "'" + inner + "'";
        used.insert("T:" + inner);
    } else if (sub < 18) {
        k.kind = Kind::Text;
        k.style = TextStyle::Double;
        k.raw = "\"dq_" + std::to_string(idx) + "\\tkey\"";
        used.insert("T:dq_" + std::to_string(idx) + "\tkey");
    } else if (sub == 18) {
        k.kind = Kind::Int;
        k.style = TextStyle::Plain;
        std::string num = std::to_string(1000 + idx);
        k.raw = (rng.next() & 1u) ? num : ("0x" + ([&]{
            std::ostringstream oss; oss << std::hex << (1000 + idx); return oss.str();
        })());
        used.insert("I:" + num);
    } else {
        if (used.find("B:true") == used.end()) {
            k.kind = Kind::Bool;
            k.raw = "true";
            used.insert("B:true");
        } else if (used.find("B:false") == used.end()) {
            k.kind = Kind::Bool;
            k.raw = "false";
            used.insert("B:false");
        } else {
            k.kind = Kind::Text;
            k.style = TextStyle::Plain;
            k.raw = "f" + std::to_string(idx);
            used.insert("T:" + k.raw);
        }
    }
    k.expanded_nodes = 1;
    k.expanded_depth = 0;
    return k;
}

struct DocBuilder {
    SplitMix64 &rng;
    uint32_t max_depth;
    uint32_t max_nodes;
    uint32_t used_nodes = 0;
    uint32_t anchor_seq = 0;
    std::vector<AnchorInfo> anchors;
    bool spine_built = false;

    DocBuilder(SplitMix64 &r, uint32_t md, uint32_t mn) : rng(r), max_depth(md), max_nodes(mn) {}

    // Build a spine that guarantees exact nesting depth == max_depth.
    GenNode build_spine(uint32_t cur_depth) {
        if (cur_depth >= max_depth) {
            used_nodes += 1;
            return make_scalar(rng, true);
        }
        bool is_map = ((cur_depth + rng.range(2)) & 1u) == 0;
        GenNode node;
        node.kind = is_map ? Kind::Map : Kind::Seq;
        used_nodes += 1;
        uint32_t extra = (used_nodes + 32 < max_nodes) ? uint32_t(1 + rng.range(3)) : 0u;
        uint32_t spine_pos = extra > 0 ? uint32_t(rng.range(extra + 1)) : 0u;
        if (is_map) {
            std::unordered_set<std::string> used;
            for (uint32_t i = 0; i <= extra; ++i) {
                GenNode key = make_unique_key(rng, i, used);
                used_nodes += 1;
                GenNode val = (i == spine_pos) ? build_spine(cur_depth + 1) : make_scalar(rng, true);
                if (i != spine_pos) used_nodes += 1;
                node.entries.emplace_back(std::move(key), std::move(val));
            }
        } else {
            for (uint32_t i = 0; i <= extra; ++i) {
                GenNode val = (i == spine_pos) ? build_spine(cur_depth + 1) : make_scalar(rng, true);
                if (i != spine_pos) used_nodes += 1;
                node.items.push_back(std::move(val));
            }
        }
        recompute(node);
        return node;
    }

    static void recompute(GenNode &n) {
        if (n.kind == Kind::Seq) {
            uint32_t tot = 1;
            uint32_t md = 1;
            for (auto &it : n.items) {
                tot += it.expanded_nodes;
                md = std::max(md, 1u + it.expanded_depth);
            }
            n.expanded_nodes = tot;
            n.expanded_depth = md;
        } else if (n.kind == Kind::Map) {
            uint32_t tot = 1;
            uint32_t md = 1;
            for (auto &kv : n.entries) {
                tot += kv.first.expanded_nodes + kv.second.expanded_nodes;
                md = std::max(md, 1u + std::max(kv.first.expanded_depth, kv.second.expanded_depth));
            }
            n.expanded_nodes = tot;
            n.expanded_depth = md;
        }
    }

    GenNode expand_copy(const GenNode &n) const {
        if (n.kind == Kind::Alias) {
            for (const auto &a : anchors) {
                if (a.name == n.raw) return a.skeleton;
            }
        }
        GenNode c;
        c.kind = n.kind;
        c.expanded_nodes = n.expanded_nodes;
        c.expanded_depth = n.expanded_depth;
        if (n.kind == Kind::Seq) {
            c.items.reserve(n.items.size());
            for (const auto &it : n.items) c.items.push_back(expand_copy(it));
        } else if (n.kind == Kind::Map) {
            c.entries.reserve(n.entries.size());
            for (const auto &kv : n.entries) c.entries.emplace_back(expand_copy(kv.first), expand_copy(kv.second));
        }
        return c;
    }

    GenNode build_subtree(uint32_t cur_depth, uint32_t budget, bool in_flow) {
        if (cur_depth >= max_depth || budget <= 2 || used_nodes + 2 >= max_nodes) {
            used_nodes += 1;
            return make_scalar(rng, !in_flow);
        }

        // Try reusing an existing anchor as an alias copy if it fits depth & node budget
        if (!in_flow && !anchors.empty() && rng.range(100) < 22) {
            uint32_t start = uint32_t(rng.range(anchors.size()));
            for (size_t tries = 0; tries < anchors.size(); ++tries) {
                const AnchorInfo &a = anchors[(start + tries) % anchors.size()];
                if (cur_depth + a.depth <= max_depth &&
                    a.nodes <= budget &&
                    used_nodes + a.nodes <= max_nodes) {
                    used_nodes += a.nodes;
                    GenNode al;
                    al.kind = Kind::Alias;
                    al.raw = a.name;
                    al.expanded_nodes = a.nodes;
                    al.expanded_depth = a.depth;
                    return al;
                }
            }
        }

        bool is_map = (rng.range(100) < 62);
        bool make_flow = in_flow || (cur_depth + 2 >= max_depth && budget <= 24 && rng.range(100) < 25);
        GenNode node;
        node.kind = is_map ? Kind::Map : Kind::Seq;
        node.flow = make_flow;
        used_nodes += 1;
        uint32_t rem = budget - 1;

        uint32_t min_children = (cur_depth == 0) ? 4 : 2;
        uint32_t max_children = (cur_depth == 0) ? 14 : (make_flow ? 5 : (budget > 200 ? 12 : 7));
        if (max_depth <= 4 && budget > 400) {
            min_children = (cur_depth == 0) ? 12 : 8;
            max_children = (cur_depth == 0) ? 36 : 28;
        } else if (cur_depth <= 2 && budget > 1000) {
            min_children = 6;
            max_children = 36;
        }
        uint32_t count = min_children + uint32_t(rng.range(max_children - min_children + 1));

        // If we haven't built the required depth spine yet and we are at root, reserve child 0 for it
        bool do_spine = (!spine_built && cur_depth == 0);
        if (do_spine) spine_built = true;

        if (is_map) {
            std::unordered_set<std::string> used;
            for (uint32_t i = 0; i < count; ++i) {
                if (used_nodes + 3 >= max_nodes) break;
                GenNode key = make_unique_key(rng, i, used);
                used_nodes += 1;
                if (rem > 0) rem -= 1;
                GenNode val;
                if (do_spine && i == 0) {
                    val = build_spine(cur_depth + 1);
                    if (rem > val.expanded_nodes) rem -= val.expanded_nodes;
                    else rem = 0;
                } else {
                    uint32_t left = count - i;
                    uint32_t share = std::max(1u, rem / left);
                    if (cur_depth + 1 >= max_depth || share <= 2 || (budget < 8000 && rng.range(100) < 35) || (budget >= 8000 && rng.range(100) < 12)) {
                        val = make_scalar(rng, !make_flow);
                        used_nodes += 1;
                        if (rem > 0) rem -= 1;
                    } else {
                        uint32_t before = used_nodes;
                        val = build_subtree(cur_depth + 1, share, make_flow);
                        uint32_t spent = used_nodes - before;
                        if (rem > spent) rem -= spent;
                        else rem = 0;
                    }
                }
                node.entries.emplace_back(std::move(key), std::move(val));
            }
        } else {
            for (uint32_t i = 0; i < count; ++i) {
                if (used_nodes + 2 >= max_nodes) break;
                GenNode val;
                if (do_spine && i == 0) {
                    val = build_spine(cur_depth + 1);
                    if (rem > val.expanded_nodes) rem -= val.expanded_nodes;
                    else rem = 0;
                } else {
                    uint32_t left = count - i;
                    uint32_t share = std::max(1u, rem / left);
                    if (cur_depth + 1 >= max_depth || share <= 2 || (budget < 8000 && rng.range(100) < 35) || (budget >= 8000 && rng.range(100) < 12)) {
                        val = make_scalar(rng, !make_flow);
                        used_nodes += 1;
                        if (rem > 0) rem -= 1;
                    } else {
                        uint32_t before = used_nodes;
                        val = build_subtree(cur_depth + 1, share, make_flow);
                        uint32_t spent = used_nodes - before;
                        if (rem > spent) rem -= spent;
                        else rem = 0;
                    }
                }
                node.items.push_back(std::move(val));
            }
        }

        recompute(node);

        // Maybe register as an anchor (never inside flow, reasonable size, depth <= max_depth - 2)
        if (!in_flow && !make_flow && cur_depth >= 1 && anchors.size() < 8 &&
            node.expanded_nodes >= 12 && node.expanded_nodes <= 1500 &&
            node.expanded_depth + 2 <= max_depth && rng.range(100) < 28) {
            std::string aname = "a" + std::to_string(anchor_seq++);
            node.anchor = aname;
            AnchorInfo info;
            info.name = aname;
            info.nodes = node.expanded_nodes;
            info.depth = node.expanded_depth;
            info.skeleton = expand_copy(node);
            anchors.push_back(std::move(info));
        }
        return node;
    }
};

static void push_indent(std::string &out, uint32_t indent) {
    out.append(indent, ' ');
}

static void emit_scalar_inline(std::string &out, const GenNode &n) {
    if (!n.anchor.empty()) {
        out += '&';
        out += n.anchor;
        out += ' ';
    }
    if (n.kind == Kind::Alias) {
        out += '*';
        out += n.raw;
    } else {
        out += n.raw;
    }
}

static void emit_flow(std::string &out, const GenNode &n) {
    if (!n.anchor.empty()) {
        out += '&';
        out += n.anchor;
        out += ' ';
    }
    if (n.kind == Kind::Seq) {
        out += '[';
        for (size_t i = 0; i < n.items.size(); ++i) {
            if (i > 0) out += ", ";
            emit_flow(out, n.items[i]);
        }
        out += ']';
    } else if (n.kind == Kind::Map) {
        out += '{';
        for (size_t i = 0; i < n.entries.size(); ++i) {
            if (i > 0) out += ", ";
            emit_scalar_inline(out, n.entries[i].first);
            out += ": ";
            emit_flow(out, n.entries[i].second);
        }
        out += '}';
    } else {
        emit_scalar_inline(out, n);
    }
}

static void emit_block(std::string &out, const GenNode &n, uint32_t indent, bool after_indicator);

static void emit_literal(std::string &out, const GenNode &n, uint32_t indent) {
    if (!n.anchor.empty()) {
        out += '&';
        out += n.anchor;
        out += ' ';
    }
    out += "|-\n";
    size_t start = 0;
    while (start <= n.raw.size()) {
        size_t nl = n.raw.find('\n', start);
        if (nl == std::string::npos) nl = n.raw.size();
        push_indent(out, indent);
        out.append(n.raw, start, nl - start);
        out += '\n';
        if (nl == n.raw.size()) break;
        start = nl + 1;
    }
}

static void emit_block(std::string &out, const GenNode &n, uint32_t indent, bool after_indicator) {
    if (n.flow) {
        if (after_indicator) out += ' ';
        emit_flow(out, n);
        out += '\n';
        return;
    }
    if (n.kind == Kind::Seq) {
        if (n.items.empty()) {
            if (after_indicator) out += ' ';
            if (!n.anchor.empty()) { out += '&'; out += n.anchor; out += ' '; }
            out += "[]\n";
            return;
        }
        if (!n.anchor.empty()) {
            if (after_indicator) out += ' ';
            out += '&';
            out += n.anchor;
            out += '\n';
            for (size_t i = 0; i < n.items.size(); ++i) {
                push_indent(out, indent);
                out += '-';
                emit_block(out, n.items[i], indent + 2, true);
            }
            return;
        }
        if (after_indicator) {
            out += '\n';
        }
        for (size_t i = 0; i < n.items.size(); ++i) {
            push_indent(out, indent);
            out += '-';
            emit_block(out, n.items[i], indent + 2, true);
        }
    } else if (n.kind == Kind::Map) {
        if (n.entries.empty()) {
            if (after_indicator) out += ' ';
            if (!n.anchor.empty()) { out += '&'; out += n.anchor; out += ' '; }
            out += "{}\n";
            return;
        }
        if (!n.anchor.empty()) {
            if (after_indicator) out += ' ';
            out += '&';
            out += n.anchor;
            out += '\n';
            for (size_t i = 0; i < n.entries.size(); ++i) {
                push_indent(out, indent);
                emit_scalar_inline(out, n.entries[i].first);
                out += ':';
                emit_block(out, n.entries[i].second, indent + 2, true);
            }
            return;
        }
        if (after_indicator) {
            out += '\n';
        }
        for (size_t i = 0; i < n.entries.size(); ++i) {
            push_indent(out, indent);
            emit_scalar_inline(out, n.entries[i].first);
            out += ':';
            emit_block(out, n.entries[i].second, indent + 2, true);
        }
    } else if (n.kind == Kind::Text && n.style == TextStyle::Literal) {
        if (after_indicator) out += ' ';
        emit_literal(out, n, indent);
    } else {
        if (after_indicator) out += ' ';
        emit_scalar_inline(out, n);
        out += '\n';
    }
}

static void count_ast(const GenNode &n, const std::vector<AnchorInfo> &anchors, ScalarStats &st, bool is_alias_body) {
    if (n.kind == Kind::Alias) {
        if (!is_alias_body) st.aliases += 1;
        for (const auto &a : anchors) {
            if (a.name == n.raw) {
                count_ast(a.skeleton, anchors, st, true);
                return;
            }
        }
        return;
    }
    switch (n.kind) {
        case Kind::Null: st.nulls += 1; break;
        case Kind::Bool: st.bools += 1; break;
        case Kind::Int: st.ints += 1; break;
        case Kind::Float: st.floats += 1; break;
        case Kind::Text: st.texts += 1; break;
        case Kind::Seq:
            st.seqs += 1;
            for (const auto &it : n.items) count_ast(it, anchors, st, is_alias_body);
            break;
        case Kind::Map:
            st.maps += 1;
            for (const auto &kv : n.entries) {
                count_ast(kv.first, anchors, st, is_alias_body);
                count_ast(kv.second, anchors, st, is_alias_body);
            }
            break;
        case Kind::Alias: break;
    }
}

// Replacement templates must have deterministic skeleton matching peer.cc and hirsel/main.hirsel:
// tpl_id % 3 == 0: Map of 4 entries (scalar + nested seq of 3 ints + text + float) => 1 + 8 + 3 = 12 nodes
// tpl_id % 3 == 1: Seq of 4 items (null, bool, long text, nested map of 2 entries) => 1 + 4 + 4 = 9 nodes
// tpl_id % 3 == 2: Map of 2 entries (nested map of 2 entries + seq of 2 strings) => 1 + 4 + 4 + 2 = 11 nodes
static GenNode template_skeleton(uint16_t tpl_id) {
    GenNode n;
    uint16_t k = tpl_id % 3;
    if (k == 0) {
        n.kind = Kind::Map;
        GenNode seq; seq.kind = Kind::Seq; seq.items.resize(3);
        n.entries.emplace_back(GenNode{}, GenNode{});
        n.entries.emplace_back(GenNode{}, std::move(seq));
        n.entries.emplace_back(GenNode{}, GenNode{});
        n.entries.emplace_back(GenNode{}, GenNode{});
    } else if (k == 1) {
        n.kind = Kind::Seq;
        GenNode m; m.kind = Kind::Map;
        m.entries.emplace_back(GenNode{}, GenNode{});
        m.entries.emplace_back(GenNode{}, GenNode{});
        n.items.push_back(GenNode{});
        n.items.push_back(GenNode{});
        n.items.push_back(GenNode{});
        n.items.push_back(std::move(m));
    } else {
        n.kind = Kind::Map;
        GenNode m; m.kind = Kind::Map;
        m.entries.emplace_back(GenNode{}, GenNode{});
        m.entries.emplace_back(GenNode{}, GenNode{});
        GenNode s; s.kind = Kind::Seq; s.items.resize(2);
        n.entries.emplace_back(GenNode{}, std::move(m));
        n.entries.emplace_back(GenNode{}, std::move(s));
    }
    DocBuilder::recompute(n);
    return n;
}

static size_t child_count(const GenNode &n) {
    if (n.kind == Kind::Seq) return n.items.size();
    if (n.kind == Kind::Map) return n.entries.size();
    return 0;
}

static GenNode &child_val(GenNode &n, size_t idx) {
    if (n.kind == Kind::Seq) return n.items[idx];
    return n.entries[idx].second;
}

static std::vector<EditOp> generate_edits(SplitMix64 &rng, GenNode &skel, uint32_t target_ops) {
    std::vector<EditOp> ops;
    for (uint32_t e = 0; e < target_ops; ++e) {
        std::vector<uint32_t> path;
        GenNode *cur = &skel;
        uint32_t steps = uint32_t(rng.range(6));
        for (uint32_t s = 0; s < steps; ++s) {
            size_t cc = child_count(*cur);
            if (cc == 0) break;
            // Prefer descending into a container child with >= 2 children
            std::vector<uint32_t> cands;
            for (size_t i = 0; i < cc; ++i) {
                if (child_count(child_val(*cur, i)) >= 2) {
                    cands.push_back(uint32_t(i));
                }
            }
            if (cands.empty()) break;
            uint32_t pick = cands[rng.range(cands.size())];
            path.push_back(pick);
            cur = &child_val(*cur, pick);
        }
        size_t cc = child_count(*cur);
        if (cc == 0) continue;

        bool do_prune = (cc >= 2) && (rng.range(100) < 58);
        EditOp op;
        op.path = path;
        if (do_prune) {
            op.op = 0;
            // Prefer pruning a non-trivial subtree if available so recursive drop is exercised
            std::vector<uint32_t> subtrees;
            for (size_t i = 0; i < cc; ++i) {
                if (child_count(child_val(*cur, i)) > 0) subtrees.push_back(uint32_t(i));
            }
            if (!subtrees.empty() && rng.range(100) < 75) {
                op.child_idx = subtrees[rng.range(subtrees.size())];
            } else {
                op.child_idx = uint32_t(rng.range(cc));
            }
            if (cur->kind == Kind::Seq) {
                cur->items.erase(cur->items.begin() + ptrdiff_t(op.child_idx));
            } else {
                cur->entries.erase(cur->entries.begin() + ptrdiff_t(op.child_idx));
            }
        } else {
            op.op = 1;
            op.child_idx = uint32_t(rng.range(cc));
            op.tpl_id = uint16_t(rng.range(3));
            op.seed = uint32_t(rng.next() & 0xffffffffu);
            child_val(*cur, op.child_idx) = template_skeleton(op.tpl_id);
        }
        ops.push_back(std::move(op));
    }
    return ops;
}

static void write_u8(std::vector<uint8_t> &buf, uint8_t v) { buf.push_back(v); }
static void write_u16(std::vector<uint8_t> &buf, uint16_t v) {
    buf.push_back(uint8_t(v & 0xffu));
    buf.push_back(uint8_t((v >> 8) & 0xffu));
}
static void write_u32(std::vector<uint8_t> &buf, uint32_t v) {
    for (int i = 0; i < 4; ++i) buf.push_back(uint8_t((v >> (8 * i)) & 0xffu));
}

struct GeneratedDoc {
    uint32_t id;
    uint32_t tier_depth;
    uint32_t expanded_nodes;
    std::string yaml;
    std::vector<EditOp> edits;
};

static std::vector<uint8_t> pack_docs(const std::vector<GeneratedDoc> &docs) {
    std::vector<uint8_t> out;
    out.insert(out.end(), {'Y', 'T', 'D', '1'});
    write_u32(out, uint32_t(docs.size()));
    for (const auto &d : docs) {
        write_u32(out, d.id);
        write_u32(out, d.tier_depth);
        write_u32(out, uint32_t(d.yaml.size()));
        write_u32(out, uint32_t(d.edits.size()));
        out.insert(out.end(), d.yaml.begin(), d.yaml.end());
        for (const auto &e : d.edits) {
            write_u8(out, e.op);
            write_u8(out, uint8_t(e.path.size()));
            write_u16(out, e.tpl_id);
            write_u32(out, e.child_idx);
            write_u32(out, e.seed);
            for (uint32_t p : e.path) write_u32(out, p);
        }
    }
    return out;
}

static std::vector<uint8_t> build_refuse_pack() {
    struct RefCase {
        std::string name;
        std::string yaml;
    };
    std::vector<RefCase> cases;
    // Malformed syntax
    cases.push_back({"unclosed-flow-seq", "a: [1, 2, 3\n"});
    cases.push_back({"unclosed-flow-map", "a: {x: 1, y: 2\n"});
    cases.push_back({"unclosed-dquote", "a: \"hello world\n"});
    cases.push_back({"unclosed-squote", "a: 'hello world\n"});
    cases.push_back({"bad-escape", "a: \"bad\\qescape\"\n"});
    cases.push_back({"tab-indent", "a:\n\tb: 1\n"});
    cases.push_back({"unknown-alias", "a: *does_not_exist\n"});
    cases.push_back({"recursive-alias", "a: &loop\n  self: *loop\n"});

    // Over-depth (> 64)
    {
        std::string s;
        for (int i = 0; i < 66; ++i) s += '[';
        s += '1';
        for (int i = 0; i < 66; ++i) s += ']';
        s += '\n';
        cases.push_back({"over-depth-flow-seq-66", s});
    }
    {
        std::string s;
        for (int i = 0; i < 66; ++i) {
            s.append(size_t(i) * 2, ' ');
            s += "k" + std::to_string(i) + ":\n";
        }
        s.append(66 * 2, ' ');
        s += "1\n";
        cases.push_back({"over-depth-block-map-66", s});
    }
    {
        // Depth 34 anchored subtree referenced at depth 34 => depth 68 > 64
        std::string s = "root:\n  anch: &deep\n";
        for (int i = 0; i < 34; ++i) {
            s.append(size_t(i + 2) * 2, ' ');
            s += "a" + std::to_string(i) + ":\n";
        }
        s.append(36 * 2, ' ');
        s += "1\n  use:\n";
        for (int i = 0; i < 34; ++i) {
            s.append(size_t(i + 2) * 2, ' ');
            s += "u" + std::to_string(i) + ":\n";
        }
        s.append(36 * 2, ' ');
        s += "*deep\n";
        cases.push_back({"over-depth-alias-68", s});
    }

    // Duplicate keys
    cases.push_back({"dup-plain-str", "a: 1\nb: 2\na: 3\n"});
    cases.push_back({"dup-quoted-str", "a: 1\n\"a\": 2\n"});
    cases.push_back({"dup-int-hex", "16: a\n0x10: b\n"});
    cases.push_back({"dup-int-plus", "42: a\n+0042: b\n"});
    cases.push_back({"dup-bool-case", "true: 1\nTRUE: 2\n"});
    cases.push_back({"dup-null-tilde", "null: 1\n~: 2\n"});
    cases.push_back({"dup-float-canon", "1.0: a\n1.00: b\n"});
    cases.push_back({"dup-float-nan", ".nan: a\n.NaN: b\n"});
    {
        // >32 keys duplicate at end (hash path)
        std::string s;
        for (int i = 0; i < 40; ++i) s += "key_" + std::to_string(i) + ": " + std::to_string(i) + "\n";
        s += "key_7: 999\n";
        cases.push_back({"dup-large-map-41", s});
    }

    std::vector<uint8_t> out;
    out.insert(out.end(), {'Y', 'T', 'R', '1'});
    write_u32(out, uint32_t(cases.size()));
    for (const auto &c : cases) {
        write_u32(out, uint32_t(c.name.size()));
        write_u32(out, uint32_t(c.yaml.size()));
        out.insert(out.end(), c.name.begin(), c.name.end());
        out.insert(out.end(), c.yaml.begin(), c.yaml.end());
    }
    return out;
}

static void write_file(const std::string &path, const std::vector<uint8_t> &data) {
    std::ofstream ofs(path, std::ios::binary);
    if (!ofs) {
        std::cerr << "cannot open " << path << "\n";
        std::exit(1);
    }
    ofs.write(reinterpret_cast<const char *>(data.data()), std::streamsize(data.size()));
    if (!ofs) {
        std::cerr << "write failed " << path << "\n";
        std::exit(1);
    }
}

} // namespace

int main(int argc, char **argv) {
    if (argc < 2) {
        std::cerr << "usage: corpus OUT_DIR [--stats]\n";
        return 2;
    }
    std::string out_dir = argv[1];
    bool print_stats = (argc >= 3 && std::string(argv[2]) == "--stats");

    SplitMix64 rng(0x59414d4cULL);

    struct TierSpec {
        const char *name;
        uint32_t depth;
        uint32_t n_small;
        uint32_t n_med;
        uint32_t n_large;
        uint32_t n_xlarge;
    };
    const TierSpec tiers[3] = {
        {"d4",  4,  48, 32, 12, 4},
        {"d16", 16, 48, 32, 12, 4},
        {"d48", 48, 28, 20, 12, 4},
    };

    std::vector<std::string> manifest_lines;
    Sha256 whole_set;
    uint32_t doc_id = 0;

    for (const auto &tier : tiers) {
        std::vector<GeneratedDoc> docs;
        ScalarStats st;
        uint32_t total = tier.n_small + tier.n_med + tier.n_large + tier.n_xlarge;
        docs.reserve(total);

        for (uint32_t i = 0; i < total; ++i) {
            uint32_t budget;
            uint32_t edit_target;
            if (i < tier.n_small) {
                budget = (tier.depth == 48) ? (180 + uint32_t(rng.range(180))) : (90 + uint32_t(rng.range(140)));
                edit_target = 6;
            } else if (i < tier.n_small + tier.n_med) {
                budget = 600 + uint32_t(rng.range(1000));
                edit_target = 10;
            } else if (i < tier.n_small + tier.n_med + tier.n_large) {
                budget = 3000 + uint32_t(rng.range(5000));
                edit_target = 14;
            } else {
                // Largest docs push up to <= 65,536 owned nodes after alias expansion
                if (i == total - 1 && tier.depth == 48) {
                    budget = 65500;
                } else {
                    budget = 26000 + uint32_t(rng.range(38000));
                }
                edit_target = 16;
            }

            DocBuilder builder(rng, tier.depth, 65536);
            GenNode root = builder.build_subtree(0, budget, false);
            if (root.expanded_nodes > 65536) {
                std::cerr << "doc " << doc_id << " exceeded 65536 nodes: " << root.expanded_nodes << "\n";
                return 1;
            }

            std::string yaml;
            yaml.reserve(root.expanded_nodes * 16);
            emit_block(yaml, root, 0, false);

            GenNode skel = builder.expand_copy(root);
            std::vector<EditOp> edits = generate_edits(rng, skel, edit_target);

            count_ast(root, builder.anchors, st, false);
            st.expanded_nodes += root.expanded_nodes;
            st.yaml_bytes += yaml.size();
            st.max_doc_nodes = std::max<uint64_t>(st.max_doc_nodes, root.expanded_nodes);
            st.edits += edits.size();

            std::string doc_hash = sha256_bytes(yaml.data(), yaml.size());
            whole_set.update(yaml.data(), yaml.size());

            std::ostringstream line;
            line << doc_hash << "  doc-" << std::setw(3) << std::setfill('0') << doc_id
                 << "-" << tier.name << ".yaml";
            manifest_lines.push_back(line.str());

            docs.push_back(GeneratedDoc{doc_id, tier.depth, root.expanded_nodes, std::move(yaml), std::move(edits)});
            doc_id += 1;
        }

        std::vector<uint8_t> packed = pack_docs(docs);
        std::string pack_name = std::string(tier.name) + ".pack";
        write_file(out_dir + "/" + pack_name, packed);
        manifest_lines.push_back(sha256_bytes(packed.data(), packed.size()) + "  " + pack_name);

        if (print_stats) {
            std::cout << tier.name
                      << " docs=" << docs.size()
                      << " expanded_nodes=" << st.expanded_nodes
                      << " max_doc_nodes=" << st.max_doc_nodes
                      << " bytes=" << st.yaml_bytes
                      << " edits=" << st.edits
                      << " aliases=" << st.aliases
                      << " raw_scalars(N/B/I/F/T)=" << st.nulls << "/" << st.bools << "/"
                      << st.ints << "/" << st.floats << "/" << st.texts << "\n";
        }
    }

    std::vector<uint8_t> refuse = build_refuse_pack();
    write_file(out_dir + "/refuse.pack", refuse);
    manifest_lines.push_back(sha256_bytes(refuse.data(), refuse.size()) + "  refuse.pack");
    manifest_lines.push_back(whole_set.hex() + "  corpus-all-256.yaml");

    std::ofstream mf(out_dir + "/corpus.sha256");
    for (const auto &l : manifest_lines) mf << l << "\n";
    if (!mf) {
        std::cerr << "cannot write corpus.sha256\n";
        return 1;
    }
    return 0;
}
