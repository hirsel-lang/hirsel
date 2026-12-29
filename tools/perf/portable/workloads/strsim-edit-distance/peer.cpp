#include <rapidfuzz/distance/DamerauLevenshtein.hpp>
#include <rapidfuzz/distance/JaroWinkler.hpp>
#include <rapidfuzz/distance/Levenshtein.hpp>
#include <rapidfuzz/distance/OSA.hpp>
#include <openssl/sha.h>
#include <algorithm>
#include <chrono>
#include <cmath>
#include <codecvt>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <locale>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

using namespace std;
static_assert(sizeof(double) == 8 && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__);
constexpr size_t batch = 4096, count_pairs = 4 * batch;
using Pair = pair<u32string, u32string>;
using Answers = vector<uint64_t>;
enum Metric { Levenshtein, Osa, Damerau, JaroWinkler };
const string names[] = {"levenshtein", "osa", "damerau", "jaro-winkler"};

static vector<Pair> inputs()
{
    wstring_convert<codecvt_utf8<char32_t>, char32_t> utf;
    vector<Pair> pairs;
    pairs.reserve(count_pairs);
    for (size_t b = 0; b < 4; ++b) {
        ifstream file("pairs" + to_string(b) + ".tsv");
        string row;
        while (getline(file, row)) {
            auto tab = row.find('\t');
            if (tab == string::npos) throw runtime_error("missing separator");
            pairs.emplace_back(utf.from_bytes(row.substr(0, tab)), utf.from_bytes(row.substr(tab + 1)));
        }
        if (!file.eof() || pairs.size() != batch * (b + 1)) throw runtime_error("invalid batch");
    }
    return pairs;
}

static void sweep(Metric op, const vector<Pair>& pairs, uint64_t* dst)
{
    for (const auto& [a, b] : pairs) {
        switch (op) {
        case Levenshtein: *dst = rapidfuzz::levenshtein_distance(a, b); break;
        case Osa: *dst = rapidfuzz::osa_distance(a, b); break;
        case Damerau: *dst = rapidfuzz::damerau_levenshtein_distance(a, b); break;
        case JaroWinkler:
            double score = rapidfuzz::jaro_winkler_similarity(a, b);
            memcpy(dst, &score, sizeof score);
            break;
        }
        ++dst;
    }
}

static string digest(const Answers& results)
{
    unsigned char hash[SHA256_DIGEST_LENGTH];
    SHA256(reinterpret_cast<const unsigned char*>(results.data()), results.size() * sizeof(uint64_t), hash);
    ostringstream out;
    out << hex << setfill('0');
    for (auto v : hash) out << setw(2) << unsigned(v);
    return out.str();
}

static void rankings(const vector<Pair>& pairs)
{
    ofstream out("peer.tsv");
    out.exceptions(ios::failbit | ios::badbit);
    wstring_convert<codecvt_utf8<char32_t>, char32_t> utf;
    for (size_t b = 0; b < 4; ++b) {
        const auto& first = pairs[b * batch];
        for (auto query : {&first.first, &first.second}) {
            set<pair<size_t, u32string>> ranked;
            for (size_t i = 0; i < batch; ++i) {
                const auto& word = pairs[b * batch + i].second;
                auto d = rapidfuzz::damerau_levenshtein_distance(*query, word);
                if (d <= 3) ranked.emplace(d, word);
            }
            if (ranked.size() < 8) throw runtime_error("incomplete dictionary");
            auto it = ranked.begin();
            for (int k = 0; k < 8; ++k, ++it)
                out << b << '\t' << utf.to_bytes(*query) << '\t' << it->first << '\t'
                    << utf.to_bytes(it->second) << '\n';
        }
    }
    out.close();
}

static void check(const vector<Pair>& pairs)
{
    for (auto op : {Levenshtein, Osa, Damerau, JaroWinkler}) {
        Answers ref(count_pairs), got(count_pairs);
        sweep(op, pairs, ref.data());
        ifstream in(names[op] + ".bits", ios::binary);
        if (!in.read(reinterpret_cast<char*>(got.data()), got.size() * sizeof(uint64_t)) ||
            in.peek() != EOF) throw runtime_error("wrong output size for " + names[op]);
        double max_error = 0;
        for (size_t i = 0; i < count_pairs; ++i) {
            if (op == JaroWinkler) {
                double x, y;
                memcpy(&x, &ref[i], sizeof x);
                memcpy(&y, &got[i], sizeof y);
                if (abs(x - y) <= 1e-12 && y >= 0 && y <= 1) {
                    max_error = max(max_error, abs(x - y));
                    continue;
                }
                cerr << setprecision(17) << "expected " << x << " got " << y << '\n';
            } else if (ref[i] == got[i]) continue;
            throw runtime_error(names[op] + " mismatch at pair " + to_string(i) + " (expected bits " +
                                to_string(ref[i]) + ", got " + to_string(got[i]) + ")");
        }
        cout << names[op] << ' ' << count_pairs << ' ' << digest(ref) << '\n';
        if (op == JaroWinkler) cerr << "maximum absolute error " << setprecision(17) << max_error << '\n';
    }
    rankings(pairs);
}

static void control(const char* ctl, const char* ack, const char* command)
{
    if (!ctl || !filesystem::exists(ctl)) return;
    ofstream out(ctl);
    out << command << '\n';
    out.close();
    if (!out) throw runtime_error("perf control");
    char bytes[5];
    if (!ifstream(ack).read(bytes, sizeof bytes) || memcmp(bytes, "ack\n", sizeof bytes))
        throw runtime_error("perf acknowledgement");
}

int main(int argc, char** argv) try
{
    if (argc == 2 && string(argv[1]) == "check") {
        check(inputs());
        return 0;
    }
    if ((argc != 5 && argc != 7) || string(argv[1]) != "run")
        throw runtime_error("expected check or run METRIC PASSES SETUP [CTL ACK]");
    auto it = find(begin(names), end(names), argv[2]);
    if (it == end(names)) throw runtime_error("unknown metric");
    auto op = Metric(it - begin(names));
    size_t pos, passes = stoul(argv[3], &pos);
    if (pos != strlen(argv[3]) || passes < 1 || passes > 64) throw runtime_error("invalid pass count");
    filesystem::current_path(argv[4]);
    const auto pairs = inputs();
    Answers dst(count_pairs * passes);
    const char* ctl = argc == 7 ? argv[5] : nullptr;
    const char* ack = argc == 7 ? argv[6] : nullptr;
    control(ctl, ack, "enable");
    auto start = chrono::steady_clock::now();
    for (size_t p = 0; p < passes; ++p) sweep(op, pairs, dst.data() + p * count_pairs);
    auto elapsed = chrono::steady_clock::now() - start;
    control(ctl, ack, "disable");
    cout << "{\"op\":\"" << names[op] << "\",\"pairs\":" << dst.size() << ",\"passes\":" << passes
         << ",\"digest\":\"" << digest(dst) << "\",\"kernel_ns\":"
         << chrono::duration_cast<chrono::nanoseconds>(elapsed).count() << "}\n";
} catch (const exception& e) {
    cerr << e.what() << '\n';
    return 1;
}
