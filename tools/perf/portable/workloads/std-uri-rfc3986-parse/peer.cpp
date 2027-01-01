#include <uriparser/Uri.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

using namespace std;
namespace fs = std::filesystem;
using Clock = chrono::steady_clock;
static constexpr uint64_t COUNT = 16384;

static uint64_t mixv(uint64_t a, uint64_t b) { return (a ^ b) * 1000003; }

static vector<string> lines(const fs::path& path) {
    ifstream input(path);
    vector<string> rows;
    string s;
    while (getline(input, s)) rows.push_back(s);
    if (!input.eof() || rows.size() != COUNT) throw runtime_error("invalid corpus " + path.string());
    return rows;
}

// The input strings outlive these parsed views and uriparser's path nodes.
struct Uri {
    UriUriA value{};
    Uri() = default;
    Uri(const Uri&) = delete;
    Uri& operator=(const Uri&) = delete;
    ~Uri() { uriFreeUriMembersA(&value); }

    bool parse(const string& s) {
        return uriParseSingleUriA(&value, s.c_str(), nullptr) == URI_SUCCESS;
    }
};

static string span(const UriTextRangeA& r, const char* base) {
    if (!r.first) return "-";
    return to_string(r.first - base) + ":" + to_string(r.afterLast - base);
}

// Derive the raw path from surrounding components. Empty uriparser path
// segments can point outside the input, so their pointers are not offsets.
static string_view path_of(const string& s, const UriUriA& u) {
    const char* first = s.data();
    if (u.portText.first) first = u.portText.afterLast;
    else if (u.hostText.first) first = u.hostText.afterLast + (u.hostData.ip6 ? 1 : 0);
    else if (u.scheme.first) first = u.scheme.afterLast + 1;
    const char* end = s.data() + s.size();
    if (u.query.first) end = u.query.first - 1;
    else if (u.fragment.first) end = u.fragment.first - 1;
    return {first, size_t(end - first)};
}

static string parse_line(const string& s) {
    Uri uri;
    if (!uri.parse(s)) return "ERR\n";
    const auto& u = uri.value;
    const auto path = path_of(s, u);
    const auto start = path.data() - s.data();
    string out = "OK|" + span(u.scheme, s.data()) + "|" + span(u.userInfo, s.data()) + "|";
    if (u.hostText.first) out += u.hostData.ip6 ? "V6:" : "N:";
    out += span(u.hostText, s.data()) + "|" + span(u.portText, s.data()) + "|";
    out += to_string(start) + ":" + to_string(start + path.size()) + "|";
    return out + span(u.query, s.data()) + "|" + span(u.fragment, s.data()) + "\n";
}

struct Inputs {
    vector<string> raw, bases, refs;
    vector<Uri> base, ref;
    vector<string_view> paths, queries;

    explicit Inputs(const fs::path& root)
        : raw(lines(root / "uris.txt")), bases(lines(root / "bases.txt")),
          refs(lines(root / "refs.txt")), base(COUNT), ref(COUNT) {
        for (size_t i = 0; i < COUNT; ++i) {
            if (!base[i].parse(bases[i]) || !ref[i].parse(refs[i]))
                throw runtime_error("invalid resolution corpus");
            Uri uri;
            if (!uri.parse(raw[i])) continue;
            paths.push_back(path_of(raw[i], uri.value));
            auto q = uri.value.query;
            if (q.first) queries.emplace_back(q.first, q.afterLast - q.first);
        }
    }

    size_t units(string_view op) const {
        if (op == "parse") return raw.size();
        if (op == "resolve") return base.size();
        if (op == "decode" || op == "encode") return paths.size();
        if (op == "query") return queries.size();
        throw runtime_error("unknown operation");
    }
};

static void resolve(const Uri& base, const Uri& ref, string& out) {
    Uri result;
    int n = 0, written = 0;
    if (uriAddBaseUriA(&result.value, &ref.value, &base.value) != URI_SUCCESS ||
        uriToStringCharsRequiredA(&result.value, &n) != URI_SUCCESS)
        throw runtime_error("resolution failed");
    out.resize(n + 1);
    if (uriToStringA(out.data(), &result.value, n + 1, &written) != URI_SUCCESS || written != n + 1)
        throw runtime_error("serialization failed");
    out.resize(n);
}

static int digit(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    throw runtime_error("invalid escape");
}

static void decode(string_view s, string& out) {
    out.clear();
    for (size_t i = 0; i < s.size(); ++i) {
        if (s[i] == '%') {
            if (s.size() - i < 3) throw runtime_error("short escape");
            out.push_back(char((digit(s[i + 1]) << 4) | digit(s[i + 2])));
            i += 2;
        } else {
            out.push_back(s[i]);
        }
    }
}

static void encode(string_view s, string& out) {
    constexpr string_view allowed = "-._~!$&'()*+,;=:@/";
    constexpr char digits[] = "0123456789ABCDEF";
    out.clear();
    for (unsigned char c : s) {
        if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
            allowed.find(char(c)) != string_view::npos) {
            out.push_back(char(c));
        } else {
            out.push_back('%');
            out.push_back(digits[c >> 4]);
            out.push_back(digits[c & 15]);
        }
    }
}

// The oracle emits exact results. The timed specialization folds the same
// outputs and observed lengths, including the final cursor of each query.
template<bool oracle>
static uint64_t run_pass(const Inputs& data, string_view op, string& scratch, ostream* log = nullptr) {
    uint64_t guard = 0;
    auto observe = [&](string_view text, bool include_size) {
        if constexpr (oracle) {
            if (op == "decode") {
                constexpr char digits[] = "0123456789abcdef";
                for (unsigned char c : text) *log << digits[c >> 4] << digits[c & 15];
            } else {
                *log << text;
            }
            if (include_size) *log << '\n';
        } else {
            for (unsigned char c : text) guard = mixv(guard, c);
            if (include_size) guard = mixv(guard, text.size());
        }
    };
    if (op == "parse") {
        for (const auto& text : data.raw) observe(parse_line(text), false);
    } else if (op == "resolve") {
        for (size_t i = 0; i < data.base.size(); ++i) {
            resolve(data.base[i], data.ref[i], scratch);
            observe(scratch, true);
        }
    } else if (op == "encode" || op == "decode") {
        const bool encoding = op == "encode";
        for (auto path : data.paths) {
            if (encoding) encode(path, scratch);
            else decode(path, scratch);
            observe(scratch, true);
        }
    } else if (op == "query") {
        for (auto q : data.queries) {
            size_t at = 0;
            while (at < q.size()) {
                auto start = q.find_first_not_of('&', at);
                if (start == string_view::npos) break;
                auto end = min(q.size(), q.find('&', start));
                auto eq = min(end, q.find('=', start));
                auto value = eq < end ? eq + 1 : end;
                at = end < q.size() ? end + 1 : end;
                if constexpr (oracle)
                    *log << start << ':' << eq << ':' << value << ':' << end << ':' << at << '\n';
                else
                    guard = mixv(guard, start ^ (eq << 8) ^ (value << 16) ^ (end << 24) ^ at);
            }
            if constexpr (oracle) *log << '\n';
            else guard = mixv(guard, at);
        }
    }
    return guard;
}

static void toggle(const fs::path& work, const char* command) {
    if (work.empty()) return;
    ofstream ctl(work / "perf.ctl");
    ctl << command << '\n';
    ctl.close();
    if (!ctl) throw runtime_error("cannot write perf.ctl");
    array<char, 5> ack{};
    if (!ifstream(work / "perf.ack").read(ack.data(), ack.size()) ||
        string_view(ack.data(), ack.size()) != string_view("ack\n\0", 5))
        throw runtime_error("invalid perf acknowledgement");
}

int main(int argc, char** argv) {
    if (argc < 2) return 2;
    const string op = argv[1];
    const Inputs data(argc > 3 ? argv[3] : ".");
    string scratch;
    scratch.reserve(4096);
    if (op == "oracle") {
        for (const string name : {"parse", "resolve", "decode", "encode", "query"}) {
            ofstream log(name + ".peer");
            log.exceptions(ios::badbit | ios::failbit);
            run_pass<true>(data, name, scratch, &log);
            log.close();
        }
        return 0;
    }
    if (argc != 3 && argc != 5) return 2;
    const uint64_t passes = stoull(argv[2]);
    if (passes < 1 || passes > 64) return 2;
    const uint64_t units = data.units(op) * passes;
    const fs::path work = argc == 5 && fs::exists(fs::path(argv[4]) / "perf.ctl") ? argv[4] : "";
    uint64_t guard = 0;
    toggle(work, "enable");
    auto start = Clock::now();
    for (uint64_t k = 0; k < passes; ++k)
        guard = mixv(guard, run_pass<false>(data, op, scratch));
    auto ns = chrono::duration_cast<chrono::nanoseconds>(Clock::now() - start).count();
    toggle(work, "disable");
    cout << "{\"op\":\"" << op << "\",\"passes\":" << passes << ",\"units\":" << units
         << ",\"digest\":\"" << guard << "\",\"kernel_ns\":" << ns << "}\n";
}
